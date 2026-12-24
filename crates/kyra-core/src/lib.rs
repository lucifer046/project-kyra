//! Kyra's core.
//!
//! [`Core::handle`] is the whole request path: router first, then the safety gate, then the
//! hands, with every decision audited and every reversible action added to the undo log.
//! Anything the router doesn't know goes to the brain. The core emits [`Event`]s on a
//! broadcast bus; the tray, the console, the UI and (from milestone 3) the voice read them.

mod backup;
mod catalog;
mod config;
mod events;
pub mod extension;
mod inbox;
pub mod link;
mod memory;
pub mod proactive;
pub mod recipes;
mod research;
pub mod routines;
mod timers;
pub mod tools;
mod update;

pub use catalog::Catalogue;
pub use config::{Config, Hotkeys, Paths, UiSettings};
pub use events::{Event, State};
pub use timers::{Timers, spoken_duration};
pub use update::VERSION;

/// How a tool result that waits for the user's yes begins.
pub const NEEDS_CONFIRMATION: &str = "Not done yet:";

use kyra_brain::{Brain, BrainEvent, TurnRequest};
use kyra_hands::{Hands, Outcome, UndoOp};
use kyra_policy::{
    Action, ActionResult, AuditEntry, AuditRing, ConfirmReply, Confirmations, Risk, Status,
    read_confirmation_reply,
};
use kyra_router::{Lifecycle, Route, Router};
use kyra_store::{AuditRow, Store};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::sync::broadcast;

/// Where an utterance came from. Voice input is ignored while asleep (except "wake up");
/// typed input is always explicit and always runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Voice,
    Typed,
}

/// What the core answers to one utterance.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    /// Spoken (or printed) answer. Empty means say nothing.
    pub say: String,
    /// Kyra should exit after saying it.
    pub quit: bool,
    /// Something was said during this turn (for example a brain answer, sentence by
    /// sentence), even if `say` is empty.
    pub spoke: bool,
    /// The last thing said this turn was a question, so voice can listen for the answer
    /// without the wake word.
    pub asks: bool,
}

impl Reply {
    fn say(text: impl Into<String>) -> Self {
        Self {
            say: text.into(),
            ..Self::default()
        }
    }
    fn silent() -> Self {
        Self::default()
    }
}

struct Inner {
    state: State,
    listening: bool,
    confirmations: Confirmations,
    audit: AuditRing,
    history: Vec<(String, String)>,
}

pub struct Core {
    router: Router,
    hands: Arc<dyn Hands>,
    brain: Arc<dyn Brain>,
    store: Mutex<Store>,
    inner: Mutex<Inner>,
    timers: Timers,
    bus: broadcast::Sender<Event>,
    said: std::sync::atomic::AtomicUsize,
    last_said: Mutex<String>,
    /// UIs subscribed over the link (dashboard, orb, command bar).
    pub(crate) ui_subscribers: std::sync::atomic::AtomicUsize,
    /// The Chrome bridge, once kyra.exe has started it. Browser actions fail politely
    /// without it.
    browser: std::sync::OnceLock<kyra_bridge::Bridge>,
    /// Saved routines (`routines.toml`) and the trigger engine. See `routines.rs`.
    pub(crate) routines: Mutex<kyra_routines::RoutineStore>,
    pub(crate) engine: Mutex<kyra_routines::Engine>,
    /// Kyra's folders, for backups and reports. Set by kyra.exe.
    pub(crate) paths: std::sync::OnceLock<Paths>,
    /// Research reports: the researcher, a handle to this core for background work, and the
    /// report being written. See `research.rs`.
    pub(crate) research: std::sync::OnceLock<research::ResearchSetup>,
    pub(crate) me: std::sync::OnceLock<std::sync::Weak<Core>>,
    pub(crate) research_job: Mutex<Option<(String, tokio::task::JoinHandle<()>)>>,
    pub(crate) updates: kyra_update::UpdateSettings,
    /// Notifications already reported (this run only). See `inbox.rs`.
    pub(crate) inbox: Mutex<inbox::Inbox>,
    /// Proactive suggestions: settings, the decision state, the suggestion waiting for a yes,
    /// and when you last spoke. See `proactive.rs`.
    pub(crate) suggestions: proactive::SuggestionSettings,
    pub(crate) proactive: Mutex<proactive::Engine>,
    pub(crate) offer: Mutex<Option<proactive::Offer>>,
    pub(crate) last_heard: Mutex<Option<std::time::Instant>>,
    /// Saved page recipes (`recipes.toml`) and a replay waiting for your yes. See `recipes.rs`.
    pub(crate) recipes: Mutex<recipes::RecipeBook>,
    pub(crate) recipe_resume: Mutex<Option<recipes::Resume>>,
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Results that are the user's own content (pages, history, memory, screen text): the audit
/// log keeps their length, not their text.
fn returns_private_text(action: &Action) -> bool {
    kyra_bridge::actions::returns_private_text(action)
        || matches!(
            action.key().as_str(),
            "memory.list" | "screen.read" | "inbox.read"
        )
}

/// Maps an app name in a routine trigger to process names, using the catalogue first.
fn app_resolver(catalogue: &Catalogue) -> kyra_routines::engine::AppResolver {
    let apps: Vec<(Vec<String>, Vec<String>)> = catalogue
        .app
        .iter()
        .map(|a| {
            let processes = a
                .processes
                .iter()
                .map(|p| p.to_lowercase().trim_end_matches(".exe").to_owned())
                .collect();
            (a.names.clone(), processes)
        })
        .collect();
    Box::new(move |app: &str| {
        let wanted = app.trim().to_lowercase();
        apps.iter()
            .find(|(names, procs)| !procs.is_empty() && names.contains(&wanted))
            .map(|(_, procs)| procs.clone())
            .unwrap_or_else(|| vec![kyra_routines::engine::default_process_name(app)])
    })
}

/// The question asked before a CONFIRM action runs.
fn confirmation_prompt(action: &Action, reason: &str) -> String {
    match action.key().as_str() {
        "system.shutdown" => "This will shut down your computer. Should I go ahead?".into(),
        "system.restart" => "This will restart your computer. Should I go ahead?".into(),
        "system.sign_out" => "This will sign you out of Windows. Should I go ahead?".into(),
        "system.sleep" => "This will put your computer to sleep. Should I go ahead?".into(),
        "system.wifi_off" => {
            "Turning off Wi-Fi will cut your internet connection. Should I go ahead?".into()
        }
        "window.close_all" => "This asks every open window to close. Should I go ahead?".into(),
        "screen.brightness_set" => format!(
            "Brightness at {} percent may make the screen hard to read. Should I go ahead?",
            action.get("level").unwrap_or("0")
        ),
        "kyra.quit" => "Close Kyra completely? Say yes to confirm.".into(),
        "memory.forget_all" => {
            "Forget everything you've asked me to remember? This can't be undone, though a backup can bring it back. Should I go ahead?".into()
        }
        "backup.restore" => "Restore your last backup? I'll save the current state first, so you can go back. Should I go ahead?".into(),
        "browser.tabs_close_others" => {
            "Close every other tab in this window? Pinned tabs stay. Should I go ahead?".into()
        }
        "browser.tab_close" => format!(
            "Close every tab that matches {}? Should I go ahead?",
            action.target.as_deref().unwrap_or("that")
        ),
        "browser.page_type" => format!(
            "Type \"{}\" and press Enter? That may send it. Should I go ahead?",
            action.get("text").unwrap_or("")
        ),
        "browser.chat_send" => format!(
            "Send \"{}\" to {} on WhatsApp? Should I go ahead?",
            action.get("text").unwrap_or(""),
            action.target.as_deref().unwrap_or("that chat")
        ),
        "browser.chat_action" if action.get("op") == Some("call") => format!(
            "Start a WhatsApp {} call with {}? Should I go ahead?",
            action.get("kind").unwrap_or("voice"),
            action.target.as_deref().unwrap_or("the open chat")
        ),
        "browser.chat_action" => format!(
            "React {} to the last message in {}? Should I go ahead?",
            action.get("emoji").unwrap_or("👍"),
            action.target.as_deref().unwrap_or("the open chat")
        ),
        "browser.meet_action" if action.get("op") == Some("chat") => format!(
            "Send \"{}\" to everyone in the Meet chat? Should I go ahead?",
            action.get("text").unwrap_or("")
        ),
        "browser.meet_action" if action.get("op") == Some("share") => format!(
            "Share your {} in the Meet call? Everyone in it will see it, and you'll choose exactly what in Chrome's picker. Should I go ahead?",
            action.get("surface").unwrap_or("screen")
        ),
        "browser.meet_action" => "Leave the Meet call? Should I go ahead?".into(),
        "browser.page_act" if action.get("op") == Some("press") => format!(
            "Press {} in {}? That may send or submit it. Should I go ahead?",
            action.get("key").unwrap_or("Enter"),
            action.target.as_deref().unwrap_or("that field")
        ),
        "browser.page_act" => format!(
            "Click {} in Chrome? {}. Should I go ahead?",
            action.target.as_deref().unwrap_or("that"),
            capitalise(reason)
        ),
        "browser.page_click" => format!(
            "Click {} in Chrome? {}. Should I go ahead?",
            action.target.as_deref().unwrap_or("that"),
            capitalise(reason)
        ),
        _ => format!("Just checking, because {reason}. Should I go ahead?"),
    }
}

impl Core {
    pub fn new(
        config: &Config,
        catalogue: &Catalogue,
        hands: Arc<dyn Hands>,
        brain: Arc<dyn Brain>,
        store: Store,
    ) -> Self {
        let (bus, _) = broadcast::channel(256);
        Self {
            router: Router::new(&config.assistant_name, catalogue.site.clone())
                .with_variants(&config.voice.name_variants),
            hands,
            brain,
            store: Mutex::new(store),
            inner: Mutex::new(Inner {
                state: State::Idle,
                listening: true,
                confirmations: Confirmations::new(Duration::from_secs(
                    config.confirm_seconds.max(5),
                )),
                audit: AuditRing::new(256),
                history: Vec::new(),
            }),
            timers: Timers::default(),
            bus,
            said: std::sync::atomic::AtomicUsize::new(0),
            last_said: Mutex::new(String::new()),
            ui_subscribers: std::sync::atomic::AtomicUsize::new(0),
            browser: std::sync::OnceLock::new(),
            routines: Mutex::new(kyra_routines::RoutineStore::in_memory()),
            engine: Mutex::new(kyra_routines::Engine::new(app_resolver(catalogue))),
            paths: std::sync::OnceLock::new(),
            research: std::sync::OnceLock::new(),
            me: std::sync::OnceLock::new(),
            research_job: Mutex::new(None),
            updates: config.updates.clone(),
            inbox: Mutex::new(inbox::Inbox::default()),
            suggestions: config.suggestions.clone(),
            proactive: Mutex::new(proactive::Engine::default()),
            offer: Mutex::new(None),
            last_heard: Mutex::new(None),
            recipes: Mutex::new(recipes::RecipeBook::default()),
            recipe_resume: Mutex::new(None),
        }
    }

    /// Tells the core where Kyra's files are (backups, reports). Only the first call counts.
    pub fn set_paths(&self, paths: Paths) {
        let _ = self.paths.set(paths);
    }

    /// Gives the core the running Chrome bridge. Only the first call counts.
    pub fn attach_browser(&self, bridge: kyra_bridge::Bridge) {
        let _ = self.browser.set(bridge);
    }

    /// The Chrome bridge, if it was started.
    pub fn browser(&self) -> Option<&kyra_bridge::Bridge> {
        self.browser.get()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.bus.subscribe()
    }

    pub fn state(&self) -> State {
        self.inner.lock().expect("core").state
    }

    pub fn listening(&self) -> bool {
        self.inner.lock().expect("core").listening
    }

    fn set_state(&self, state: State) {
        let changed = {
            let mut inner = self.inner.lock().expect("core");
            let changed = inner.state != state;
            inner.state = state;
            changed
        };
        if changed {
            let _ = self.bus.send(Event::State(state));
        }
    }

    fn emit(&self, event: Event) {
        if let Event::Said(text) = &event {
            self.said.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut last) = self.last_said.lock() {
                last.clone_from(text);
            }
        }
        let _ = self.bus.send(event);
    }

    /// Says something outside a turn (a voice problem, a notice). Printed and spoken.
    pub fn announce(&self, text: &str) {
        if !text.is_empty() {
            self.emit(Event::Said(text.to_owned()));
        }
    }

    /// Shows a transient state from outside the core (the voice loop's listening, the
    /// speaker's speaking). Never overrides sleep.
    pub fn indicate(&self, state: State) {
        if self.state() != State::Asleep && state != State::Asleep {
            self.set_state(state);
        }
    }

    /// Kyra is closing: tells the UI, the voice threads and every subscriber.
    pub fn shutdown(&self) {
        self.emit(Event::Quit);
    }

    /// Stops speech without anything else (push-to-talk interrupts Kyra talking).
    pub fn handle_stop_speaking(&self) {
        self.emit(Event::StopSpeaking);
    }

    /// Starts the brain ahead of a question, on the wake word.
    pub async fn warm_brain(&self) {
        self.brain.warm().await;
    }

    /// The whole request path for one utterance.
    pub async fn handle(&self, text: &str, source: Source) -> Reply {
        let text = text.trim();
        if text.is_empty() {
            return Reply::silent();
        }
        self.emit(Event::Heard(text.to_owned()));
        *self.last_heard.lock().expect("last heard") = Some(std::time::Instant::now());
        let before = self.said.load(std::sync::atomic::Ordering::SeqCst);
        let mut reply = self.handle_inner(text, source).await;
        if !reply.say.is_empty() {
            self.emit(Event::Said(reply.say.clone()));
        }
        reply.spoke = self.said.load(std::sync::atomic::Ordering::SeqCst) != before;
        reply.asks = reply.spoke
            && self
                .last_said
                .lock()
                .is_ok_and(|l| l.trim_end().ends_with('?'));
        if reply.quit {
            self.emit(Event::Quit);
        }
        reply
    }

    async fn handle_inner(&self, text: &str, source: Source) -> Reply {
        // 1. A pending confirmation gets first look, so "yes"/"no" can't be read as commands.
        let pending = {
            let mut inner = self.inner.lock().expect("core");
            inner.confirmations.peek().cloned()
        };
        if let Some(action) = pending {
            match read_confirmation_reply(text) {
                Some(ConfirmReply::Yes) => {
                    let action = self.inner.lock().expect("core").confirmations.consume();
                    return match action {
                        Some(a) if a.key() == "kyra.quit" => Reply {
                            say: "Goodbye.".into(),
                            quit: true,
                            ..Reply::default()
                        },
                        Some(a) => {
                            let said = self.run(a.clone(), "confirmed").await;
                            match self.resume_recipe(&a).await {
                                Some(rest) => Reply::say(format!("{said} {}", rest.message)),
                                None => Reply::say(said),
                            }
                        }
                        None => Reply::say("That question has expired. Ask me again."),
                    };
                }
                Some(ConfirmReply::No) => {
                    self.inner.lock().expect("core").confirmations.cancel();
                    self.recipe_resume.lock().expect("resume").take();
                    self.audit(
                        &action,
                        Risk::Confirm,
                        "declined by you",
                        "Cancelled",
                        "Okay, I won't.",
                    );
                    return Reply::say("Okay, I won't.");
                }
                None => {
                    // A new command replaces the question rather than leaving it hanging.
                    self.inner.lock().expect("core").confirmations.cancel();
                    self.recipe_resume.lock().expect("resume").take();
                }
            }
        }

        // 2. A suggestion's "want me to...?": yes runs the offered request, no makes that
        // kind of suggestion rarer, anything else drops it.
        if let Some(offer) = self.take_offer() {
            match read_confirmation_reply(text) {
                Some(ConfirmReply::Yes) => {
                    return Box::pin(self.handle_inner(&offer.follow_up, source)).await;
                }
                Some(ConfirmReply::No) => {
                    self.decline_offer(offer.kind);
                    return Reply::say("Okay.");
                }
                None => {}
            }
        }

        let route = self.router.route(text);
        let asleep = self.state() == State::Asleep;
        if asleep && source == Source::Voice {
            return match route {
                Route::Lifecycle(Lifecycle::Wake) => self.lifecycle(Lifecycle::Wake),
                Route::Lifecycle(Lifecycle::Quit) => self.lifecycle(Lifecycle::Quit),
                _ => Reply::silent(),
            };
        }

        // Your routines by name or phrase ("run morning", "good night").
        if let Some(action) = self.routine_command(text) {
            return Reply::say(self.gate_from(action, "router").await);
        }

        match route {
            Route::Empty => Reply::silent(),
            Route::Lifecycle(lc) => self.lifecycle(lc),
            Route::Undo => Reply::say(self.undo().await),
            Route::Clarify(question) => Reply::say(question),
            Route::Action(action) => {
                let action = memory::keep_original_wording(action, text);
                Reply::say(self.gate(action).await)
            }
            Route::Brain(question) => Reply::say(self.ask_brain(question).await),
        }
    }

    fn lifecycle(&self, lc: Lifecycle) -> Reply {
        match lc {
            Lifecycle::Interrupt => {
                self.brain.interrupt();
                self.emit(Event::StopSpeaking);
                if self.state() != State::Asleep {
                    self.set_state(State::Idle);
                }
                Reply::silent()
            }
            Lifecycle::PauseListening => {
                self.inner.lock().expect("core").listening = false;
                self.emit(Event::MicrophoneOpen(false));
                Reply::say("Microphone off. Say or type start listening when you want me back.")
            }
            Lifecycle::ResumeListening => {
                self.inner.lock().expect("core").listening = true;
                self.emit(Event::MicrophoneOpen(true));
                Reply::say("I'm listening.")
            }
            Lifecycle::Sleep => {
                self.set_state(State::Asleep);
                Reply::say("Going to sleep. Say wake up when you need me.")
            }
            Lifecycle::Wake => {
                let was_asleep = self.state() == State::Asleep;
                self.set_state(State::Idle);
                Reply::say(if was_asleep {
                    "I'm awake."
                } else {
                    "I'm here."
                })
            }
            Lifecycle::Quit => {
                let prompt = confirmation_prompt(&Action::new("kyra", "quit"), "");
                Reply::say(
                    self.inner
                        .lock()
                        .expect("core")
                        .confirmations
                        .request(Action::new("kyra", "quit"), prompt),
                )
            }
        }
    }

    /// The safety gate. Every action from the router (and, from milestone 2, from the brain's
    /// tool calls) goes through here.
    pub async fn gate(&self, action: Action) -> String {
        self.gate_from(action, "router").await
    }

    pub async fn gate_from(&self, action: Action, source: &str) -> String {
        let verdict = self.verdict(&action, source);
        match verdict.risk {
            Risk::Deny => {
                let said = format!("I won't do that: {}.", verdict.reason);
                self.audit_from(
                    source,
                    &action,
                    Risk::Deny,
                    &verdict.reason,
                    "Blocked",
                    &said,
                );
                said
            }
            Risk::Confirm => {
                let prompt = self
                    .routine_prompt(&action)
                    .unwrap_or_else(|| confirmation_prompt(&action, &verdict.reason));
                self.audit_from(
                    source,
                    &action,
                    Risk::Confirm,
                    &verdict.reason,
                    "Asked",
                    &prompt,
                );
                self.inner
                    .lock()
                    .expect("core")
                    .confirmations
                    .request(action, prompt)
            }
            Risk::Allow => self.run(action, source).await,
        }
    }

    /// Runs an action that the gate allowed (or that you confirmed).
    async fn run(&self, action: Action, source: &str) -> String {
        self.run_result(action, source).await.message
    }

    /// A step of a recipe the gate allowed, with its status.
    pub(crate) async fn run_checked(&self, action: Action) -> ActionResult {
        self.run_result(action, "recipe").await
    }

    async fn run_result(&self, action: Action, source: &str) -> ActionResult {
        self.set_state(State::Thinking);
        let outcome = match action.key().as_str() {
            "timer.set" => {
                let secs: u64 = action
                    .get("seconds")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(60);
                Outcome::done(ActionResult::ok(self.timers.start(secs, self.bus.clone())))
            }
            "timer.cancel" => Outcome::done(ActionResult::ok(self.timers.cancel())),
            "timer.status" => Outcome::done(ActionResult::ok(self.timers.status())),
            "info.time" => Outcome::done(ActionResult::ok(
                chrono::Local::now().format("It's %-I:%M %p.").to_string(),
            )),
            "info.date" => Outcome::done(ActionResult::ok(
                chrono::Local::now()
                    .format("Today is %A, %-d %B %Y.")
                    .to_string(),
            )),
            key if key.starts_with("memory.") => Outcome::done(self.run_memory_action(&action)),
            key if key.starts_with("backup.") => Outcome::done(self.run_backup_action(&action)),
            "research.start" => Outcome::done(self.run_research_action(&action)),
            "inbox.read" => Outcome::done(self.run_inbox_action(&action).await),
            "proactive.on" | "proactive.off" => Outcome::done(self.run_proactive_action(&action)),
            "kyra.update_check" => Outcome::done(self.run_update_action().await),
            "kyra.extension_setup" => Outcome::done(self.run_extension_setup().await),
            key if key.starts_with("recipe.") => {
                Outcome::done(self.run_recipe_action(&action).await)
            }
            key if key.starts_with("routine.") => {
                Outcome::done(self.run_routine_action(&action).await)
            }
            key if key.starts_with("browser.") && key != "browser.open_site" => {
                match self.browser.get() {
                    Some(bridge) => Outcome::done(kyra_bridge::run(bridge, &action).await),
                    None => Outcome::done(ActionResult::failed(
                        "The Chrome bridge isn't running. Check [browser] in config.toml, or another Kyra may be using its port.",
                    )),
                }
            }
            _ => {
                let hands = self.hands.clone();
                let a = action.clone();
                tokio::task::spawn_blocking(move || hands.execute(&a))
                    .await
                    .unwrap_or_else(|_| {
                        Outcome::done(ActionResult::failed("Something went wrong doing that."))
                    })
            }
        };
        if let Some(op) = &outcome.undo
            && let Ok(json) = serde_json::to_string(op)
            && let Err(e) = self
                .store
                .lock()
                .expect("store")
                .push_undo(&action.key(), &json)
        {
            tracing::warn!(error = %e, "undo log write failed");
        }
        let status = format!("{:?}", outcome.result.status);
        let risk = if source == "confirmed" {
            Risk::Confirm
        } else {
            Risk::Allow
        };
        // Page text, history and tab titles are the user's own browsing: not for the log.
        let logged = if returns_private_text(&action) {
            format!("({} characters, not logged)", outcome.result.message.len())
        } else {
            outcome.result.message.clone()
        };
        self.audit_from(source, &action, risk, "", &status, &logged);
        if self.state() != State::Asleep {
            self.set_state(State::Idle);
        }
        outcome.result
    }

    async fn undo(&self) -> String {
        let last = self.store.lock().expect("store").last_undo();
        let row = match last {
            Ok(Some(row)) => row,
            Ok(None) => return "There's nothing to undo.".into(),
            Err(e) => {
                tracing::warn!(error = %e, "undo log read failed");
                return "I couldn't read what to undo.".into();
            }
        };
        let Ok(op) = serde_json::from_str::<UndoOp>(&row.op_json) else {
            let _ = self.store.lock().expect("store").mark_undone(row.id);
            return "I can't undo that one.".into();
        };
        let hands = self.hands.clone();
        let op_for_hands = op.clone();
        let result = tokio::task::spawn_blocking(move || hands.undo(&op_for_hands))
            .await
            .unwrap_or_else(|_| ActionResult::failed("Something went wrong undoing that."));
        let _ = self.store.lock().expect("store").mark_undone(row.id);
        let action = Action::new("kyra", "undo").target(row.action);
        self.audit(
            &action,
            Risk::Allow,
            "",
            &format!("{:?}", result.status),
            &result.message,
        );
        result.message
    }

    async fn ask_brain(&self, question: String) -> String {
        self.set_state(State::Thinking);
        let history = self.inner.lock().expect("core").history.clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let request = TurnRequest {
            text: question.clone(),
            history,
            memory: self.memories(),
        };
        let brain = self.brain.clone();
        let turn = tokio::spawn(async move { brain.turn(request, tx).await });
        let mut answer = Vec::new();
        while let Some(event) = rx.recv().await {
            match event {
                BrainEvent::Sentence(s) => {
                    self.emit(Event::Said(s.clone()));
                    answer.push(s);
                }
                BrainEvent::ToolUse { name, input } => {
                    tracing::info!(tool = %name, %input, "brain tool call")
                }
                BrainEvent::Done => break,
            }
        }
        let result = turn
            .await
            .unwrap_or_else(|e| Err(kyra_brain::BrainError::Crashed(e.to_string())));
        if self.state() != State::Asleep {
            self.set_state(State::Idle);
        }
        match result {
            Ok(()) => {
                let text = answer.join(" ");
                let mut inner = self.inner.lock().expect("core");
                inner.history.push((question, text));
                let len = inner.history.len();
                if len > 6 {
                    inner.history.drain(..len - 6);
                }
                // Sentences were already emitted one by one; the reply repeats nothing.
                String::new()
            }
            Err(e) => e.spoken(),
        }
    }

    /// Runs one tool call from the brain (or from any MCP client) through the safety gate.
    /// Returns the text sent back to the brain. A CONFIRM action asks the user out loud and
    /// tells the brain to wait; the user's own "yes" runs it.
    pub async fn call_tool(&self, name: &str, args: &serde_json::Value) -> Result<String, String> {
        match tools::to_action(name, args)? {
            tools::ToolCall::Undo => Ok(self.undo().await),
            tools::ToolCall::Action(action) => {
                let verdict = self.verdict(&action, "brain");
                let text = self.gate_from(action, "brain").await;
                match verdict.risk {
                    Risk::Allow => Ok(text),
                    Risk::Confirm => {
                        self.emit(Event::Said(text.clone()));
                        Ok(format!(
                            "{NEEDS_CONFIRMATION} Kyra asked the user \"{text}\" and will act only if they say yes. Tell them briefly that you asked, then stop. Do not call this tool again."
                        ))
                    }
                    Risk::Deny => Err(text),
                }
            }
        }
    }

    fn audit(&self, action: &Action, risk: Risk, reason: &str, outcome: &str, message: &str) {
        self.audit_from("router", action, risk, reason, outcome, message);
    }

    fn audit_from(
        &self,
        source: &str,
        action: &Action,
        risk: Risk,
        reason: &str,
        outcome: &str,
        message: &str,
    ) {
        tracing::info!(source, action = %action, risk = risk.as_str(), reason, outcome, "decision");
        let entry = AuditEntry {
            at: SystemTime::now(),
            source: source.to_owned(),
            action: action.to_string(),
            risk: risk.as_str().to_owned(),
            reason: reason.to_owned(),
            outcome: outcome.to_owned(),
        };
        self.inner.lock().expect("core").audit.push(entry);
        let row = AuditRow {
            at_unix: 0,
            source: source.to_owned(),
            action: action.to_string(),
            risk: risk.as_str().to_owned(),
            reason: reason.to_owned(),
            outcome: outcome.to_owned(),
            message: message.to_owned(),
        };
        if let Err(e) = self.store.lock().expect("store").record_audit(&row) {
            tracing::warn!(error = %e, "audit write failed");
        }
        self.emit(Event::Action {
            key: action.key(),
            risk: risk.as_str().to_owned(),
            outcome: outcome.to_owned(),
        });
    }

    /// Recent decisions, newest first, for `kyra actions` and the Actions screen.
    pub fn recent_actions(&self, limit: u32) -> Vec<AuditRow> {
        self.store
            .lock()
            .expect("store")
            .recent_audit(limit)
            .unwrap_or_default()
    }

    /// True if the last result was a failure the user should hear about. Kept for callers
    /// that want to colour console output.
    pub fn is_failure(result: &ActionResult) -> bool {
        !matches!(result.status, Status::Ok)
    }
}

#[cfg(test)]
mod tests;
