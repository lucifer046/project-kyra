//! `kayra-ui.exe`: Kayra's orb, command bar and dashboard.
//!
//! A separate process from the core, so Kayra stays light when no window is open. It talks to
//! the running `kayra.exe` over the local link (`kayra-link`): it subscribes to events (state,
//! what was heard and said, actions) and sends typed commands, push-to-talk and requests.
//!
//! ```text
//! kayra-ui                    show the orb (and the dashboard if the orb is off)
//! kayra-ui --show dashboard   show a surface: orb | bar | dashboard
//! ```
//!
//! If a UI is already running, a second start just asks it (through the core) to show the
//! requested surface and exits.

// A windowed app in release builds: no console window behind the orb.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Used by the Windows app; on other platforms only its tests use it.
#[cfg_attr(not(windows), allow(dead_code))]
mod model;

#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() {
    if let Err(e) = app::run() {
        eprintln!("Kayra's UI could not start: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("kayra-ui runs on Windows only.");
}
