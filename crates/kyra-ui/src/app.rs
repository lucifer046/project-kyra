//! The Windows UI: three Slint windows on the main thread, and a tokio thread that keeps the
//! link to the core open. UI → core requests go over a channel; core → UI events come back
//! through `upgrade_in_event_loop`, because Slint objects live on the UI thread only.

/// Code generated from ui/*.slint by build.rs. Lints don't apply to generated code.
#[allow(clippy::all, clippy::todo, unused)]
mod generated {
    slint::include_modules!();
}
use generated::*;

use crate::model::{
    CATALOG_TEMPLATE, CHAT_LIMIT, ROUTINES_TEMPLATE, UiConfig, config_dir, data_dir, parse_show,
    short_time,
};
use kyra_link::{ActionRow, CoreClient, EventStream, LinkEvent, RoutineList};
use slint::{ComponentHandle, Model, ModelRc, PhysicalPosition, SharedString, VecModel, Weak};
use std::rc::Rc;
use std::time::Duration;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SPI_GETCLIENTAREAANIMATION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::{BOOL, w};

/// Requests from the UI to the core.
enum Req {
    Command(String),
    Talk,
    Actions,
    Routines,
    Routine {
        verb: &'static str,
        name: String,
        enabled: bool,
    },
    Stats,
    Status,
    StartsWithWindows(bool),
}

/// Weak handles to the three windows, safe to move to the link thread.
#[derive(Clone)]
struct Ui {
    orb: Weak<OrbWindow>,
    bar: Weak<CommandBar>,
    dash: Weak<Dashboard>,
}

fn single_instance() -> bool {
    // SAFETY: creating a named mutex; GetLastError says whether it already existed. The handle
    // is kept for the life of the process on purpose.
    unsafe {
        let Ok(_handle) = CreateMutexW(None, true, w!("Local\\KyraUI")) else {
            return true;
        };
        GetLastError() != ERROR_ALREADY_EXISTS
    }
}

fn animations_enabled() -> bool {
    let mut on = BOOL(1);
    // SAFETY: reads one BOOL system parameter into a local.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut on as *mut BOOL as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    on.as_bool()
}

fn screen_size() -> (i32, i32) {
    // SAFETY: trivial metrics query.
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn open_in_notepad(path: &std::path::Path) {
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
}

fn show_bar(bar: &CommandBar) {
    let (w, h) = screen_size();
    let scale = bar.window().scale_factor();
    let width = (640.0 * scale) as i32;
    bar.window()
        .set_position(PhysicalPosition::new((w - width) / 2, h / 4));
    let _ = bar.show();
    bar.invoke_focus_input();
}

fn place_orb(orb: &OrbWindow) {
    let (w, h) = screen_size();
    let scale = orb.window().scale_factor();
    let size = (76.0 * scale) as i32;
    orb.window().set_position(PhysicalPosition::new(
        w - size - (24.0 * scale) as i32,
        h - size - (72.0 * scale) as i32,
    ));
}

impl Ui {
    fn show(&self, what: &str, tx: &UnboundedSender<Req>) {
        match what {
            "bar" => {
                let _ = self.bar.upgrade_in_event_loop(|bar| show_bar(&bar));
            }
            "orb" => {
                let _ = self.orb.upgrade_in_event_loop(|orb| {
                    let _ = orb.show();
                });
            }
            _ => {
                let _ = self.dash.upgrade_in_event_loop(|dash| {
                    let _ = dash.show();
                });
                let _ = tx.send(Req::Status);
                let _ = tx.send(Req::Stats);
                let _ = tx.send(Req::Actions);
            }
        }
    }

    fn connected(&self, yes: bool) {
        let _ = self.dash.upgrade_in_event_loop(move |d| {
            d.set_connected(yes);
            if !yes {
                d.set_state("offline".into());
            }
        });
        let _ = self
            .bar
            .upgrade_in_event_loop(move |b| b.set_connected(yes));
        let _ = self.orb.upgrade_in_event_loop(move |o| {
            o.set_state(if yes { "idle" } else { "asleep" }.into())
        });
    }

    fn apply(&self, event: LinkEvent, tx: &UnboundedSender<Req>) {
        match event {
            LinkEvent::State { state } => {
                let s = state.clone();
                let _ = self
                    .orb
                    .upgrade_in_event_loop(move |o| o.set_state(s.into()));
                let _ = self
                    .dash
                    .upgrade_in_event_loop(move |d| d.set_state(state.into()));
            }
            LinkEvent::Microphone { open } => {
                let _ = self
                    .orb
                    .upgrade_in_event_loop(move |o| o.set_microphone(open));
                let _ = self
                    .dash
                    .upgrade_in_event_loop(move |d| d.set_microphone(open));
            }
            LinkEvent::Heard { text } => self.chat(true, text),
            LinkEvent::Said { text } => {
                let reply = text.clone();
                let _ = self
                    .bar
                    .upgrade_in_event_loop(move |b| b.set_reply(reply.into()));
                self.chat(false, text);
            }
            LinkEvent::Action { .. } => {
                let _ = tx.send(Req::Actions);
            }
            LinkEvent::ShowUi { what } => self.show(&what, tx),
            LinkEvent::Timer { .. } => {}
            LinkEvent::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    }

    fn chat(&self, from_user: bool, text: String) {
        let _ = self.dash.upgrade_in_event_loop(move |d| {
            if from_user {
                d.set_last_heard(text.clone().into());
            } else {
                d.set_last_said(text.clone().into());
            }
            let chat = d.get_chat();
            if let Some(model) = chat.as_any().downcast_ref::<VecModel<ChatLine>>() {
                model.push(ChatLine {
                    from_user,
                    text: text.into(),
                });
                while model.row_count() > CHAT_LIMIT {
                    model.remove(0);
                }
            }
        });
    }

    fn set_routines(&self, list: RoutineList) {
        let items: Vec<RoutineItem> = list
            .routines
            .into_iter()
            .map(|r| RoutineItem {
                name: r.name.into(),
                description: r.description.into(),
                enabled: r.enabled,
                once: r.once,
            })
            .collect();
        let error = list.error.unwrap_or_default();
        let _ = self.dash.upgrade_in_event_loop(move |d| {
            d.set_routines_error(error.into());
            let routines = d.get_routines();
            if let Some(model) = routines.as_any().downcast_ref::<VecModel<RoutineItem>>() {
                model.set_vec(items);
            }
        });
    }

    fn set_actions(&self, rows: Vec<ActionRow>) {
        let now = chrono::Local::now().timestamp();
        let items: Vec<ActionItem> = rows
            .into_iter()
            .map(|r| ActionItem {
                time: short_time(r.at_unix, now).into(),
                action: r.action.into(),
                risk: r.risk.into(),
                outcome: r.outcome.into(),
                message: r.message.into(),
                source: r.source.into(),
            })
            .collect();
        let _ = self.dash.upgrade_in_event_loop(move |d| {
            let actions = d.get_actions();
            if let Some(model) = actions.as_any().downcast_ref::<VecModel<ActionItem>>() {
                model.set_vec(items);
            }
        });
    }
}

async fn next_event(stream: &mut Option<EventStream>) -> Option<LinkEvent> {
    match stream {
        Some(s) => s.next().await,
        None => std::future::pending().await,
    }
}

async fn client(slot: &mut Option<CoreClient>) -> Option<&mut CoreClient> {
    if slot.is_none() {
        *slot = CoreClient::connect(&data_dir()).await;
    }
    slot.as_mut()
}

async fn handle(req: Req, slot: &mut Option<CoreClient>, ui: &Ui) {
    let Some(c) = client(slot).await else { return };
    let ok = match req {
        Req::Command(text) => c.command(&text).await.is_ok(),
        Req::Talk => c.push_to_talk().await.is_ok(),
        Req::Actions => match c.actions(150).await {
            Ok(rows) => {
                ui.set_actions(rows);
                true
            }
            Err(_) => false,
        },
        Req::Routines => match c.routines().await {
            Ok(list) => {
                ui.set_routines(list);
                true
            }
            Err(_) => false,
        },
        Req::Routine {
            verb,
            name,
            enabled,
        } => {
            let ok = c.routine(verb, &name, enabled).await.is_ok();
            if let Ok(list) = c.routines().await {
                ui.set_routines(list);
            }
            ok
        }
        Req::Stats => {
            let system = c.info("system").await.unwrap_or_default();
            let battery = c.info("battery").await.unwrap_or_default();
            let _ = ui.dash.upgrade_in_event_loop(move |d| {
                d.set_system_line(system.into());
                d.set_battery_line(battery.into());
            });
            true
        }
        Req::StartsWithWindows(on) => {
            // The same command as saying it, so it passes the gate and lands in Actions.
            let text = if on {
                "start with windows"
            } else {
                "dont start with windows"
            };
            let ok = c.command(text).await.is_ok();
            // Windows has the last word: show what it really is now.
            if let Ok(st) = c.status().await {
                let _ = ui.dash.upgrade_in_event_loop(move |d| {
                    d.set_starts_with_windows(st.starts_with_windows)
                });
            }
            ok
        }
        Req::Status => match c.status().await {
            Ok(st) => {
                let state = st.state.clone();
                let _ = ui.orb.upgrade_in_event_loop(move |o| {
                    o.set_state(state.into());
                    o.set_microphone(st.listening);
                });
                let st2 = c.status().await.unwrap_or_default();
                let _ = ui.dash.upgrade_in_event_loop(move |d| {
                    d.set_state(st2.state.into());
                    d.set_microphone(st2.listening);
                    d.set_brain(st2.brain.into());
                    d.set_version(st2.version.into());
                    d.set_starts_with_windows(st2.starts_with_windows);
                });
                true
            }
            Err(_) => false,
        },
    };
    if !ok {
        *slot = None; // reconnect on the next request
    }
}

/// Keeps one event subscription and one request connection to the core, reconnecting every
/// few seconds while Kyra isn't running.
async fn link_task(mut rx: UnboundedReceiver<Req>, tx: UnboundedSender<Req>, ui: Ui) {
    let mut events: Option<EventStream> = None;
    let mut requests: Option<CoreClient> = None;
    let mut was_connected = None;
    loop {
        if events.is_none() {
            if let Some(c) = CoreClient::connect(&data_dir()).await {
                events = c.subscribe().await.ok();
            }
            let now = events.is_some();
            if was_connected != Some(now) {
                ui.connected(now);
                if now {
                    let _ = tx.send(Req::Status);
                }
                was_connected = Some(now);
            }
        }
        tokio::select! {
            event = next_event(&mut events) => match event {
                Some(e) => ui.apply(e, &tx),
                None => {
                    events = None;
                    requests = None;
                }
            },
            req = rx.recv() => match req {
                Some(r) => handle(r, &mut requests, &ui).await,
                None => return,
            },
            _ = tokio::time::sleep(Duration::from_secs(3)), if events.is_none() => {}
        }
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let requested = parse_show(&args);
    let config = UiConfig::load();

    if !single_instance() {
        // Another kyra-ui is running: ask it, through the core, to show what was asked.
        let what = requested.unwrap_or_else(|| "dashboard".into());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        rt.block_on(async {
            if let Some(mut c) = CoreClient::connect(&data_dir()).await {
                let _ = c.show_ui(&what).await;
            }
        });
        return Ok(());
    }

    let orb = OrbWindow::new()?;
    let bar = CommandBar::new()?;
    let dash = Dashboard::new()?;

    let reduce = !animations_enabled();
    orb.global::<Theme>().set_reduce_motion(reduce);
    bar.global::<Theme>().set_reduce_motion(reduce);
    dash.global::<Theme>().set_reduce_motion(reduce);

    dash.set_chat(ModelRc::from(Rc::new(VecModel::<ChatLine>::default())));
    dash.set_actions(ModelRc::from(Rc::new(VecModel::<ActionItem>::default())));
    dash.set_routines(ModelRc::from(Rc::new(VecModel::<RoutineItem>::default())));
    let suggestions = Rc::new(VecModel::<SharedString>::default());
    bar.set_suggestions(ModelRc::from(suggestions.clone()));
    dash.set_config_path(
        config_dir()
            .join("config.toml")
            .display()
            .to_string()
            .into(),
    );
    dash.set_hotkeys_text(config.hotkeys_text().into());

    let (tx, rx) = unbounded_channel::<Req>();
    let ui = Ui {
        orb: orb.as_weak(),
        bar: bar.as_weak(),
        dash: dash.as_weak(),
    };

    // ── Orb ──
    {
        let tx1 = tx.clone();
        orb.on_talk(move || {
            let _ = tx1.send(Req::Talk);
        });
        let ui2 = ui.clone();
        let tx2 = tx.clone();
        orb.on_open_dashboard(move || ui2.show("dashboard", &tx2));
        let weak = orb.as_weak();
        orb.on_dragged(move |dx, dy| {
            if let Some(o) = weak.upgrade() {
                let scale = o.window().scale_factor();
                let p = o.window().position();
                o.window().set_position(PhysicalPosition::new(
                    p.x + (dx * scale) as i32,
                    p.y + (dy * scale) as i32,
                ));
            }
        });
    }

    // ── Command bar ──
    {
        let model = suggestions.clone();
        bar.on_query(move |text| {
            let list: Vec<SharedString> = if text.trim().is_empty() {
                Vec::new()
            } else {
                kyra_router::Router::suggestions(&text)
                    .into_iter()
                    .take(6)
                    .map(SharedString::from)
                    .collect()
            };
            model.set_vec(list);
        });
        let tx = tx.clone();
        let weak = bar.as_weak();
        bar.on_run(move |text| {
            if let Some(b) = weak.upgrade() {
                b.set_reply("…".into());
            }
            let _ = tx.send(Req::Command(text.to_string()));
        });
        let weak = bar.as_weak();
        bar.on_dismiss(move || {
            if let Some(b) = weak.upgrade() {
                let _ = b.hide();
                b.set_reply("".into());
            }
        });
    }

    // ── Dashboard ──
    {
        let tx1 = tx.clone();
        dash.on_command(move |text| {
            let _ = tx1.send(Req::Command(text.to_string()));
        });
        let tx2 = tx.clone();
        dash.on_talk(move || {
            let _ = tx2.send(Req::Talk);
        });
        let tx3 = tx.clone();
        dash.on_undo_last(move || {
            let _ = tx3.send(Req::Command("undo".into()));
        });
        let tx4 = tx.clone();
        dash.on_refresh_actions(move || {
            let _ = tx4.send(Req::Actions);
        });
        let tx5 = tx.clone();
        dash.on_refresh_routines(move || {
            let _ = tx5.send(Req::Routines);
        });
        let tx6 = tx.clone();
        dash.on_run_routine(move |name| {
            let _ = tx6.send(Req::Routine {
                verb: "run",
                name: name.to_string(),
                enabled: true,
            });
        });
        let tx7 = tx.clone();
        dash.on_enable_routine(move |name, on| {
            let _ = tx7.send(Req::Routine {
                verb: "enable",
                name: name.to_string(),
                enabled: on,
            });
        });
        dash.on_open_routines(|| {
            let path = config_dir().join("routines.toml");
            if !path.exists() {
                let _ = std::fs::create_dir_all(config_dir());
                let _ = std::fs::write(&path, ROUTINES_TEMPLATE);
            }
            open_in_notepad(&path);
        });
        let tx8 = tx.clone();
        dash.on_refresh_settings(move || {
            let _ = tx8.send(Req::Status);
        });
        let tx9 = tx.clone();
        dash.on_set_starts_with_windows(move |on| {
            let _ = tx9.send(Req::StartsWithWindows(on));
        });
        dash.on_open_config(|| open_in_notepad(&config_dir().join("config.toml")));
        dash.on_open_catalog(|| {
            let path = config_dir().join("catalog.toml");
            if !path.exists() {
                let _ = std::fs::create_dir_all(config_dir());
                let _ = std::fs::write(&path, CATALOG_TEMPLATE);
            }
            open_in_notepad(&path);
        });
        dash.on_open_logs(|| {
            let _ = std::process::Command::new("explorer.exe")
                .arg(data_dir().join("logs"))
                .spawn();
        });
        // Closing the dashboard leaves the orb; with the orb switched off, the UI exits.
        let orb_on = config.ui.orb;
        dash.window().on_close_requested(move || {
            if !orb_on {
                let _ = slint::quit_event_loop();
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    // Refresh the PC stats every 30 seconds while the dashboard is open.
    let stats_timer = slint::Timer::default();
    {
        let tx = tx.clone();
        let weak = dash.as_weak();
        stats_timer.start(
            slint::TimerMode::Repeated,
            Duration::from_secs(30),
            move || {
                if weak.upgrade().is_some_and(|d| d.window().is_visible()) {
                    let _ = tx.send(Req::Stats);
                }
            },
        );
    }

    // The link runs on its own thread with a small runtime.
    {
        let ui = ui.clone();
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("kyra-ui-link".into())
            .spawn(move || {
                if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    rt.block_on(link_task(rx, tx, ui));
                }
            })?;
    }

    // What to show first.
    if config.ui.orb {
        orb.show()?;
        place_orb(&orb);
    }
    match requested.as_deref() {
        Some("bar") => show_bar(&bar),
        Some("dashboard") => ui.show("dashboard", &tx),
        Some("orb") | None if config.ui.orb => {}
        _ => ui.show("dashboard", &tx),
    }

    slint::run_event_loop_until_quit()?;
    Ok(())
}
