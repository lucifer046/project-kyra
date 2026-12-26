//! The tray icon, global hotkeys and the Windows message loop. Everything here runs on the
//! main thread, as Windows requires for the tray and hotkeys; the core runs on its own tokio
//! threads and talks back through posted thread messages.

use anyhow::Result;
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use kyra_core::{Config, Core, Event, Paths, Source, State};
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MSG,
    MessageBoxW, PostThreadMessageW, SW_SHOWNORMAL, TranslateMessage, WM_APP, WM_QUIT,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Posted to the main thread when the core's state changes.
const WM_KYRA_STATE: u32 = WM_APP + 1;

/// Holds the named mutex that keeps Kyra to one copy per user session.
pub struct InstanceLock(HANDLE);

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // SAFETY: closing the mutex handle we created.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub fn single_instance() -> Option<InstanceLock> {
    // SAFETY: creating a named mutex; GetLastError tells us whether it already existed.
    unsafe {
        let handle = CreateMutexW(None, true, w!("Local\\KyraCore")).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(InstanceLock(handle))
    }
}

/// Ends the message loop from any thread.
#[derive(Clone, Copy)]
pub struct Quitter(u32);

impl Quitter {
    pub fn current_thread() -> Self {
        // SAFETY: trivial query.
        Self(unsafe { GetCurrentThreadId() })
    }

    pub fn quit(&self) {
        // SAFETY: posting WM_QUIT to the main thread's queue.
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }

    fn post_state(&self) {
        // SAFETY: posting a private message to the main thread's queue.
        unsafe {
            let _ = PostThreadMessageW(self.0, WM_KYRA_STATE, WPARAM(0), LPARAM(0));
        }
    }
}

fn state_code(s: State) -> u8 {
    match s {
        State::Idle => 0,
        State::Listening => 1,
        State::Thinking => 2,
        State::Speaking => 3,
        State::Asleep => 4,
    }
}

/// A round dot in the state's colour: amber for active states, graphite when idle, dim
/// when asleep. Drawn in code so there is no image file to ship.
fn dot_icon(state: u8) -> Option<Icon> {
    let (r, g, b, a): (u8, u8, u8, u8) = match state {
        1..=3 => (0xF5, 0xA6, 0x23, 0xFF),
        4 => (0x5A, 0x5A, 0x5E, 0xB0),
        _ => (0xC8, 0x8A, 0x2E, 0xFF),
    };
    let size = 32u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let c = (size as f32 - 1.0) / 2.0;
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            let edge = (14.5 - d).clamp(0.0, 1.0);
            let ring = if state == 0 && d < 7.0 { 0.55 } else { 1.0 };
            rgba.extend_from_slice(&[r, g, b, (f32::from(a) * edge * ring) as u8]);
        }
    }
    Icon::from_rgba(rgba, size, size).ok()
}

fn open_folder(path: &std::path::Path) {
    let p = HSTRING::from(path.as_os_str());
    // SAFETY: ShellExecuteW opening a folder path we own.
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(p.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// A timer rang: a sound and a small on-top message, on its own thread so nothing waits.
pub fn notify_timer(label: &str) {
    let text = HSTRING::from(format!("Your {label} is done."));
    std::thread::spawn(move || {
        // SAFETY: a beep and a modal message box owned by this thread.
        unsafe {
            let _ = MessageBeep(MB_ICONINFORMATION);
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                w!("Kyra"),
                MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    });
}

/// Shows a kyra-ui surface ("orb", "bar", "dashboard"): asks the running UI through the
/// core, or starts kyra-ui.exe from the same folder as kyra.exe.
pub fn open_ui(core: &Core, what: &str) {
    if core.show_ui(what) {
        return;
    }
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("kyra-ui.exe")));
    match exe {
        Some(path) if path.exists() => {
            use std::os::windows::process::CommandExt;
            if let Err(e) = std::process::Command::new(&path)
                .args(["--show", what])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW: no console in debug builds
                .spawn()
            {
                tracing::warn!(error = %e, "kyra-ui did not start");
            }
        }
        _ => tracing::warn!(
            "kyra-ui.exe not found next to kyra.exe; build it with cargo build -p kyra-ui"
        ),
    }
}

enum MenuAction {
    Dashboard,
    Listening,
    Sleep,
    Startup,
    Logs,
    Quit,
}

pub fn run(
    core: Arc<Core>,
    config: &Config,
    rt: tokio::runtime::Handle,
    quitter: Quitter,
    paths: &Paths,
    push_to_talk: Option<kyra_voice::PushToTalk>,
) -> Result<()> {
    // ── Menu ──
    let status = MenuItem::new("Kyra: idle", false, None);
    let listening = CheckMenuItem::new("Listening", true, true, None);
    let sleep = MenuItem::new("Go to sleep", true, None);
    let dashboard = MenuItem::new("Open dashboard", true, None);
    let startup = CheckMenuItem::new(
        "Start with Windows",
        true,
        kyra_hands::startup_enabled(),
        None,
    );
    let logs = MenuItem::new("Open log folder", true, None);
    let quit = MenuItem::new("Quit Kyra", true, None);
    let menu = Menu::new();
    menu.append_items(&[
        &status,
        &PredefinedMenuItem::separator(),
        &dashboard,
        &listening,
        &sleep,
        &PredefinedMenuItem::separator(),
        &startup,
        &logs,
        &quit,
    ])?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(format!("{}: idle", config.assistant_name))
        .with_icon(dot_icon(0).ok_or_else(|| anyhow::anyhow!("tray icon"))?)
        .build()?;

    // Menu clicks arrive on the event handler; map them to actions and run them on the core.
    let ids = [
        (dashboard.id().clone(), MenuAction::Dashboard),
        (listening.id().clone(), MenuAction::Listening),
        (sleep.id().clone(), MenuAction::Sleep),
        (startup.id().clone(), MenuAction::Startup),
        (logs.id().clone(), MenuAction::Logs),
        (quit.id().clone(), MenuAction::Quit),
    ];
    let menu_core = core.clone();
    let menu_rt = rt.clone();
    let logs_dir = paths.logs();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let Some((_, action)) = ids.iter().find(|(id, _)| *id == event.id) else {
            return;
        };
        match action {
            MenuAction::Listening => {
                let text = if menu_core.listening() {
                    "stop listening"
                } else {
                    "start listening"
                };
                let c = menu_core.clone();
                menu_rt.spawn(async move {
                    c.handle(text, Source::Typed).await;
                });
            }
            MenuAction::Sleep => {
                let text = if menu_core.state() == State::Asleep {
                    "wake up"
                } else {
                    "go to sleep"
                };
                let c = menu_core.clone();
                menu_rt.spawn(async move {
                    c.handle(text, Source::Typed).await;
                });
            }
            MenuAction::Startup => {
                // The check mark has already flipped; this makes Windows agree with it.
                let text = if kyra_hands::startup_enabled() {
                    "dont start with windows"
                } else {
                    "start with windows"
                };
                let c = menu_core.clone();
                menu_rt.spawn(async move {
                    c.handle(text, Source::Typed).await;
                });
            }
            MenuAction::Dashboard => open_ui(&menu_core, "dashboard"),
            MenuAction::Logs => open_folder(&logs_dir),
            MenuAction::Quit => quitter.quit(),
        }
    })));

    // ── Hotkeys ──
    let hotkeys = GlobalHotKeyManager::new()?;
    // Registers one hotkey from config; returns its id, or None if it can't be used.
    let register = |text: &str, what: &str| -> Option<u32> {
        match HotKey::from_str(text) {
            Ok(k) => match hotkeys.register(k) {
                Ok(()) => Some(k.id()),
                Err(e) => {
                    tracing::warn!(error = %e, hotkey = text, what, "hotkey taken by another app");
                    None
                }
            },
            Err(e) => {
                tracing::warn!(error = %e, hotkey = text, what, "hotkey not understood");
                None
            }
        }
    };
    let stop_id = register(&config.hotkeys.stop, "stop");
    let talk_id = if push_to_talk.is_some() {
        register(&config.hotkeys.push_to_talk, "push to talk")
    } else {
        None
    };
    let bar_id = register(&config.hotkeys.command_bar, "command bar");
    let dashboard_id = register(&config.hotkeys.dashboard, "dashboard");
    let key_core = core.clone();
    let key_rt = rt.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state != HotKeyState::Pressed {
            return;
        }
        if Some(event.id) == stop_id {
            let c = key_core.clone();
            key_rt.spawn(async move {
                c.handle("stop", Source::Typed).await;
            });
        } else if Some(event.id) == talk_id
            && let Some(ptt) = &push_to_talk
        {
            key_core.handle_stop_speaking();
            ptt.press();
        } else if Some(event.id) == bar_id {
            open_ui(&key_core, "bar");
        } else if Some(event.id) == dashboard_id {
            open_ui(&key_core, "dashboard");
        }
    }));

    // ── State to tray: the core's events are turned into a posted message ──
    let latest = Arc::new(AtomicU8::new(0));
    let latest_writer = latest.clone();
    let mut events = core.subscribe();
    rt.spawn(async move {
        while let Ok(event) = events.recv().await {
            match event {
                Event::State(s) => {
                    latest_writer.store(state_code(s), Ordering::Relaxed);
                    quitter.post_state();
                }
                Event::MicrophoneOpen(_) => quitter.post_state(),
                // Switched by voice or on the dashboard: the menu's check mark follows.
                Event::Action { key, .. } if key.starts_with("kyra.startup_") => {
                    quitter.post_state()
                }
                Event::Quit => quitter.quit(),
                _ => {}
            }
        }
    });

    tracing::info!("tray ready");
    let names = ["idle", "listening", "thinking", "speaking", "asleep"];
    let mut msg = MSG::default();
    // SAFETY: the standard Win32 message loop on the thread that owns the tray and hotkeys.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.hwnd.is_invalid() && msg.message == WM_KYRA_STATE {
                let code = latest.load(Ordering::Relaxed);
                let name = names.get(code as usize).copied().unwrap_or("idle");
                let mic = if core.listening() {
                    ""
                } else {
                    ", microphone off"
                };
                let _ = tray.set_tooltip(Some(format!("{}: {name}{mic}", config.assistant_name)));
                let _ = tray.set_icon(dot_icon(code));
                status.set_text(format!("Kyra: {name}"));
                listening.set_checked(core.listening());
                startup.set_checked(kyra_hands::startup_enabled());
                sleep.set_text(if code == 4 { "Wake up" } else { "Go to sleep" });
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(hotkeys);
    drop(tray);
    Ok(())
}
