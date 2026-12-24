//! Running routines: the core side of `kayra-routines`.
//!
//! * [`routine_loop`] looks at the PC every few seconds (only what the enabled routines
//!   need), asks the engine which routines fire, and runs them.
//! * `Core::execute_routine` runs the steps in order. Every step goes through the safety gate:
//!   a DENY step is skipped and said; a CONFIRM step runs only if you approved exactly that
//!   action when the routine was saved, and otherwise asks you out loud as usual.
//! * Saving a routine (`create_routine` from the brain) is itself gated: if any step is
//!   risky, Kayra asks once, naming the risky steps, and remembers your yes as `approved`.
//! * "run <name>", a routine's phrase, "list my routines", "turn off the <name> routine" and
//!   "delete the <name> routine" are answered here, before the router.

use crate::Core;
use crate::tools::{self, NOT_IN_A_ROUTINE};
use kayra_policy::{Action, ActionResult, Risk, Verdict, classify};
use kayra_router::{Route, clean, strip_fillers};
use kayra_routines::{Engine, Routine, Step, Trigger};
use std::sync::Arc;
use std::time::Duration;

/// How often triggers are checked.
pub const TICK: Duration = Duration::from_secs(5);

/// What a risky step does, in words, for "should I go ahead?" questions.
pub(crate) fn spoken_action(action: &Action) -> String {
    let target = action.target.as_deref().unwrap_or("");
    match action.key().as_str() {
        "system.shutdown" => "shut down the computer".into(),
        "system.restart" => "restart the computer".into(),
        "system.sign_out" => "sign you out of Windows".into(),
        "system.sleep" => "put the computer to sleep".into(),
        "system.wifi_off" => "turn off Wi-Fi".into(),
        "window.close_all" => "close every window".into(),
        "browser.tabs_close_others" => "close your other Chrome tabs".into(),
        "browser.tab_close" => format!("close every {target} tab"),
        "browser.page_click" => format!("click {target} in Chrome"),
        "browser.page_type" => "type and press Enter in Chrome".into(),
        "screen.brightness_set" => format!(
            "set the brightness to {} percent",
            action.get("level").unwrap_or("0")
        ),
        _ => {
            let verb = action.verb.replace('_', " ");
            if target.is_empty() {
                format!("{} {verb}", action.domain)
            } else {
                format!("{verb} {target}")
            }
        }
    }
}

fn spoken_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

impl Core {
    /// Uses `path` (`%APPDATA%\Kayra\routines.toml`) for routines. Without this call they
    /// live in memory only (tests).
    pub fn load_routines(&self, path: std::path::PathBuf) -> Option<String> {
        let store = kayra_routines::RoutineStore::open(path);
        let error = store.error().map(str::to_owned);
        *self.routines.lock().expect("routines") = store;
        error
    }

    /// The saved routines, for the Routines page and `list_routines`.
    pub fn routines(&self) -> Vec<Routine> {
        self.routines.lock().expect("routines").list().to_vec()
    }

    /// The action a step would run, if it is a single action (not a brain question).
    fn step_action(&self, step: &Step) -> Option<Result<Action, String>> {
        match step {
            Step::Action { tool, args } => {
                if NOT_IN_A_ROUTINE.contains(&tool.as_str()) {
                    return Some(Err(format!("a routine can't use {tool}")));
                }
                match tools::to_action(tool, args) {
                    Ok(tools::ToolCall::Action(a)) => Some(Ok(a)),
                    Ok(tools::ToolCall::Undo) => None,
                    Err(e) => Some(Err(e)),
                }
            }
            Step::Command { text } => match self.router.route(text) {
                Route::Action(a) => Some(Ok(a)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The risky (CONFIRM) actions of a routine, or the first refusal.
    fn routine_risks(&self, routine: &Routine) -> Result<Vec<Action>, String> {
        let mut risky = Vec::new();
        for step in &routine.steps {
            match self.step_action(step) {
                Some(Err(e)) => return Err(e),
                Some(Ok(a)) => {
                    let v = classify(&a);
                    match v.risk {
                        Risk::Deny => return Err(v.reason),
                        Risk::Confirm => risky.push(a),
                        Risk::Allow => {}
                    }
                }
                None => {}
            }
        }
        Ok(risky)
    }

    /// The gate's verdict, with the routine rules on top of `kayra_policy::classify`.
    pub(crate) fn verdict(&self, action: &Action, source: &str) -> Verdict {
        let named = || {
            action
                .target
                .as_deref()
                .and_then(|n| self.routines.lock().expect("routines").find(n).cloned())
        };
        match action.key().as_str() {
            "routine.create" => {
                let Some(routine) = parse_routine(action) else {
                    return Verdict {
                        risk: Risk::Deny,
                        reason: "the routine could not be read".into(),
                    };
                };
                match self.routine_risks(&routine) {
                    Err(reason) => Verdict {
                        risk: Risk::Deny,
                        reason: format!("one of its steps isn't allowed ({reason})"),
                    },
                    Ok(risky) if !risky.is_empty() => Verdict {
                        risk: Risk::Confirm,
                        reason: "it has steps that would run without asking again".into(),
                    },
                    Ok(_) => Verdict {
                        risk: Risk::Allow,
                        reason: String::new(),
                    },
                }
            }
            // From the brain (which reads pages and mail), running a routine with approved
            // risky steps or deleting one asks you first. From you, it just happens.
            "routine.run"
                if source == "brain" && named().is_some_and(|r| !r.approved.is_empty()) =>
            {
                Verdict {
                    risk: Risk::Confirm,
                    reason: "that routine has steps you approved to run without asking".into(),
                }
            }
            "recipe.delete" if source == "brain" => Verdict {
                risk: Risk::Confirm,
                reason: "deleting a recipe can't be undone".into(),
            },
            "routine.delete" if source == "brain" => Verdict {
                risk: Risk::Confirm,
                reason: "deleting a routine can't be undone".into(),
            },
            _ => classify(action),
        }
    }

    /// The question for a routine action, or `None` for the usual one.
    pub(crate) fn routine_prompt(&self, action: &Action) -> Option<String> {
        match action.key().as_str() {
            "routine.create" => {
                let routine = parse_routine(action)?;
                let risky: Vec<String> = self
                    .routine_risks(&routine)
                    .ok()?
                    .iter()
                    .map(spoken_action)
                    .collect();
                Some(format!(
                    "Save the routine \"{}\", {}? When it runs it will {} without asking again. Should I go ahead?",
                    routine.name,
                    routine.trigger.describe(),
                    spoken_list(&risky)
                ))
            }
            "routine.run" => Some(format!(
                "Run the routine \"{}\" now? Should I go ahead?",
                action.target.as_deref().unwrap_or("")
            )),
            "routine.delete" => Some(format!(
                "Delete the routine \"{}\"? Should I go ahead?",
                action.target.as_deref().unwrap_or("")
            )),
            _ => None,
        }
    }

    /// Runs a `routine.*` action the gate allowed.
    pub(crate) async fn run_routine_action(&self, action: &Action) -> ActionResult {
        let name = action.target.as_deref().unwrap_or("").trim();
        match action.verb.as_str() {
            "create" => {
                let Some(mut routine) = parse_routine(action) else {
                    return ActionResult::failed("I couldn't read that routine.");
                };
                let risky = match self.routine_risks(&routine) {
                    Ok(r) => r,
                    Err(e) => return ActionResult::blocked(format!("I won't save that: {e}.")),
                };
                routine.approved = risky.iter().map(Action::fingerprint).collect();
                routine.created = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
                let description = routine.describe();
                let waits_for_download = routine.trigger == Trigger::DownloadFinished {};
                let result = self.routines.lock().expect("routines").upsert(routine);
                match result {
                    Err(e) => ActionResult::failed(format!("I couldn't save it: {e}")),
                    Ok(replaced) => {
                        let mut text = format!(
                            "{} it: {description}.",
                            if replaced { "Updated" } else { "Saved" }
                        );
                        if waits_for_download && !self.downloading_now().await {
                            text.push_str(
                                " I don't see a download in progress, so it runs after the next one finishes.",
                            );
                        }
                        ActionResult::ok(text)
                    }
                }
            }
            "list" => {
                let routines = self.routines();
                let error = self
                    .routines
                    .lock()
                    .expect("routines")
                    .error()
                    .map(str::to_owned);
                if let Some(e) = error {
                    return ActionResult::failed(format!(
                        "Your routines file has a mistake, so none are running: {e}"
                    ));
                }
                if routines.is_empty() {
                    return ActionResult::ok("You have no routines yet.");
                }
                let lines: Vec<String> = routines
                    .iter()
                    .map(|r| {
                        format!(
                            "{}{}: {}",
                            r.name,
                            if r.enabled { "" } else { " (off)" },
                            r.trigger.describe()
                        )
                    })
                    .collect();
                ActionResult::ok(format!(
                    "You have {} routine{}. {}.",
                    routines.len(),
                    if routines.len() == 1 { "" } else { "s" },
                    lines.join(". ")
                ))
            }
            "run" => {
                let found = self.routines.lock().expect("routines").find(name).cloned();
                match found {
                    None => ActionResult::not_found(format!("There's no routine called {name}.")),
                    Some(r) => {
                        // Boxed: a routine's steps go back through the gate and `run`.
                        Box::pin(self.execute_routine(r, false)).await;
                        ActionResult::ok("")
                    }
                }
            }
            "delete" => match self.routines.lock().expect("routines").remove(name) {
                Ok(r) => ActionResult::ok(format!("Deleted the routine {}.", r.name)),
                Err(e) => ActionResult::not_found(format!("I couldn't: {e}.")),
            },
            "enable" => {
                let on = action.get("enabled") != Some("false");
                match self
                    .routines
                    .lock()
                    .expect("routines")
                    .set_enabled(name, on)
                {
                    Ok(()) => ActionResult::ok(format!(
                        "The routine {name} is {}.",
                        if on { "on" } else { "off" }
                    )),
                    Err(e) => ActionResult::not_found(format!("I couldn't: {e}.")),
                }
            }
            other => ActionResult::failed(format!("Kayra has no routine action called {other}.")),
        }
    }

    async fn downloading_now(&self) -> bool {
        let hands = self.hands.clone();
        let needs = kayra_routines::Needs {
            downloads: true,
            ..Default::default()
        };
        tokio::task::spawn_blocking(move || hands.sense(&needs).downloading)
            .await
            .ok()
            .flatten()
            .unwrap_or(false)
    }

    /// Runs one step's action through the gate, honouring the routine's approvals.
    async fn gate_step(&self, action: Action, routine: &Routine) {
        let verdict = classify(&action);
        match verdict.risk {
            Risk::Deny => {
                let said = format!("I skipped a step of {}: {}.", routine.name, verdict.reason);
                self.audit_from(
                    "routine",
                    &action,
                    Risk::Deny,
                    &verdict.reason,
                    "Blocked",
                    &said,
                );
                self.announce(&said);
            }
            Risk::Confirm if routine.approved.contains(&action.fingerprint()) => {
                let said = self.run(action, "routine").await;
                self.announce(&said);
            }
            Risk::Confirm => {
                // Not approved when saved (the file was edited, or the step came from the
                // brain at run time): ask now, like any other risky action.
                let said = self.gate_from(action, "routine").await;
                self.announce(&said);
            }
            Risk::Allow => {
                let said = self.run(action, "routine").await;
                self.announce(&said);
            }
        }
    }

    /// Runs a routine's steps in order. `triggered` is true when a trigger started it (Kayra
    /// says so first); false when you asked for it.
    pub async fn execute_routine(&self, routine: Routine, triggered: bool) {
        tracing::info!(routine = %routine.name, triggered, "running routine");
        if routine.once {
            let _ = self
                .routines
                .lock()
                .expect("routines")
                .remove(&routine.name);
        }
        self.announce(&format!("Running your routine {}.", routine.name));
        for step in &routine.steps {
            match step {
                Step::Say { text } => self.announce(text),
                Step::Wait { seconds } => {
                    tokio::time::sleep(Duration::from_secs((*seconds).min(3600))).await;
                }
                Step::Ask { text } => {
                    let said = Box::pin(self.ask_brain(text.clone())).await;
                    self.announce(&said);
                }
                Step::Command { text } => match self.router.route(text) {
                    Route::Action(a) => Box::pin(self.gate_step(a, &routine)).await,
                    Route::Undo => {
                        let said = self.undo().await;
                        self.announce(&said);
                    }
                    Route::Brain(q) => {
                        let said = Box::pin(self.ask_brain(q)).await;
                        self.announce(&said);
                    }
                    Route::Clarify(q) => self.announce(&q),
                    Route::Empty | Route::Lifecycle(_) => {}
                },
                Step::Action { .. } => match self.step_action(step) {
                    Some(Ok(a)) => Box::pin(self.gate_step(a, &routine)).await,
                    Some(Err(e)) => {
                        self.announce(&format!("I skipped a step of {}: {e}.", routine.name))
                    }
                    None => {
                        let said = self.undo().await;
                        self.announce(&said);
                    }
                },
            }
        }
    }

    /// Routine phrases and commands said or typed by you. `None` lets the router have it.
    pub(crate) fn routine_command(&self, text: &str) -> Option<Action> {
        let t = norm(text);
        let routine = |name: &str| -> Option<Routine> {
            let name = name
                .trim()
                .trim_start_matches("the ")
                .trim_start_matches("my ")
                .trim_end_matches(" routine")
                .trim();
            self.routines
                .lock()
                .expect("routines")
                .list()
                .iter()
                .find(|r| norm(&r.name) == name)
                .cloned()
        };
        if matches!(
            t.as_str(),
            "list my routines"
                | "list routines"
                | "what routines do i have"
                | "show my routines"
                | "my routines"
        ) {
            return Some(Action::new("routine", "list"));
        }
        // A routine's own phrase.
        let by_phrase = self
            .routines
            .lock()
            .expect("routines")
            .list()
            .iter()
            .find(|r| {
                r.enabled && matches!(&r.trigger, Trigger::Phrase { phrase } if norm(phrase) == t)
            })
            .cloned();
        if let Some(r) = by_phrase {
            return Some(Action::new("routine", "run").target(r.name));
        }
        for (prefixes, verb, enabled) in [
            (&["run", "start", "do"][..], "run", None),
            (&["delete", "remove"][..], "delete", None),
            (
                &["turn off", "disable", "switch off", "pause"][..],
                "enable",
                Some(false),
            ),
            (
                &["turn on", "enable", "switch on", "resume"][..],
                "enable",
                Some(true),
            ),
        ] {
            for p in prefixes {
                if let Some(rest) = t.strip_prefix(&format!("{p} ")) {
                    // Delete and switch need the word "routine", so "delete the file" or
                    // "turn off wifi" never reach a routine by accident.
                    if verb != "run" && !rest.ends_with(" routine") {
                        continue;
                    }
                    if let Some(r) = routine(rest) {
                        let mut a = Action::new("routine", verb).target(r.name);
                        if let Some(on) = enabled {
                            a = a.param("enabled", on.to_string());
                        }
                        return Some(a);
                    }
                }
            }
        }
        None
    }
}

/// Spoken or typed text, cleaned the way the router cleans it.
fn norm(text: &str) -> String {
    strip_fillers(&clean(text))
}

fn parse_routine(action: &Action) -> Option<Routine> {
    serde_json::from_str(action.get("routine")?).ok()
}

/// Checks triggers every [`TICK`] and runs what fires. Runs until Kayra exits.
pub async fn routine_loop(core: Arc<Core>) {
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        tick_routines(&core, chrono::Local::now().naive_local()).await;
    }
}

/// One look: reloads a hand-edited file, reads what the triggers need, and starts every
/// routine that fires. Returns the started runs (tests wait on them).
pub async fn tick_routines(
    core: &Arc<Core>,
    now: chrono::NaiveDateTime,
) -> Vec<tokio::task::JoinHandle<()>> {
    let routines = {
        let mut store = core.routines.lock().expect("routines");
        store.reload_if_changed();
        store.list().to_vec()
    };
    if routines.iter().all(|r| !r.enabled) {
        return Vec::new();
    }
    let needs = Engine::needs(&routines);
    let snapshot = if needs.any() {
        let hands = core.hands.clone();
        tokio::task::spawn_blocking(move || hands.sense(&needs))
            .await
            .unwrap_or_default()
    } else {
        kayra_routines::Snapshot::default()
    };
    let fired = core
        .engine
        .lock()
        .expect("engine")
        .tick(&routines, now, &snapshot);
    fired
        .into_iter()
        .filter_map(|name| routines.iter().find(|r| r.name == name).cloned())
        .map(|r| {
            let core = core.clone();
            tokio::spawn(async move { core.execute_routine(r, true).await })
        })
        .collect()
}
