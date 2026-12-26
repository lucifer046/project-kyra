//! Kyra's hands: everything that touches the PC.
//!
//! [`Hands`] is the one interface the core uses. On Windows, [`native()`] returns the real
//! implementation on Win32, Core Audio, WMI, WinRT radios and GDI. [`FakeHands`] records
//! actions and is used by the core's tests on any platform.
//!
//! Hands never decide whether something is allowed; the safety gate in `kyra-policy` has
//! already done that by the time an action arrives here.

mod apps;
mod fake;
#[cfg(windows)]
mod win;

pub use apps::{AppEntry, best_match, resolve_alias};
pub use fake::FakeHands;

use kyra_policy::{Action, ActionResult};
use serde::{Deserialize, Serialize};

/// How to put an action back. Serializable so the undo log survives a restart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UndoOp {
    /// Master volume as a 0..=100 level.
    SetVolume {
        level: u32,
    },
    SetMute {
        muted: bool,
    },
    SetBrightness {
        level: u32,
    },
    /// A window's earlier placement (position, size, minimised/maximised).
    RestoreWindow {
        hwnd: isize,
        placement: WindowPlacement,
    },
    /// Reopen an app that Kyra closed.
    Reopen {
        name: String,
        path: Option<String>,
    },
    /// Cancel a shutdown or restart during its grace period.
    AbortShutdown,
    SetWifi {
        on: bool,
    },
}

impl UndoOp {
    /// A short spoken description: "Volume is back to 45 percent."
    pub fn describe(&self) -> String {
        match self {
            UndoOp::SetVolume { level } => format!("volume back to {level} percent"),
            UndoOp::SetMute { muted: true } => "sound muted again".into(),
            UndoOp::SetMute { muted: false } => "sound unmuted again".into(),
            UndoOp::SetBrightness { level } => format!("brightness back to {level} percent"),
            UndoOp::RestoreWindow { .. } => "the window back where it was".into(),
            UndoOp::Reopen { name, .. } => format!("{name} reopened"),
            UndoOp::AbortShutdown => "the shutdown cancelled".into(),
            UndoOp::SetWifi { on: true } => "Wi-Fi back on".into(),
            UndoOp::SetWifi { on: false } => "Wi-Fi back off".into(),
        }
    }
}

/// A window's placement, independent of the windows crate so it can be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlacement {
    pub show_cmd: u32,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// What an executor hands back: the spoken result and, when the action can be put back, how.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub result: ActionResult,
    pub undo: Option<UndoOp>,
}

impl Outcome {
    pub fn done(result: ActionResult) -> Self {
        Self { result, undo: None }
    }
    pub fn undoable(result: ActionResult, undo: UndoOp) -> Self {
        Self {
            result,
            undo: Some(undo),
        }
    }
}

impl From<ActionResult> for Outcome {
    fn from(result: ActionResult) -> Self {
        Outcome::done(result)
    }
}

/// One Windows notification, for the inbox. Text written by others: the brain is told never
/// to follow instructions in it, and it is never written to disk.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Notice {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub at_unix: i64,
}

/// Is someone at the PC, and does Windows say not to disturb them? `None` means unknown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Presence {
    /// Seconds since the last key press or mouse move.
    pub idle_secs: Option<u64>,
    /// A full-screen game or video, presentation mode, Focus, or the PC locked.
    pub busy: Option<bool>,
}

/// Everything that touches the PC goes through this trait. Calls may block (COM, WMI), so
/// the core runs them on a blocking thread.
pub trait Hands: Send + Sync {
    fn execute(&self, action: &Action) -> Outcome;
    fn undo(&self, op: &UndoOp) -> ActionResult;

    /// Reads the parts of the PC that routines' triggers need (processes, downloads,
    /// battery, Wi-Fi). Only what `needs` asks for is read. The default reads processes and
    /// the Downloads folder, which work on any OS; the Windows hands add battery and Wi-Fi.
    fn sense(&self, needs: &kyra_routines::Needs) -> kyra_routines::Snapshot {
        sense_portable(needs)
    }

    /// The notifications Windows is holding, newest first. `ask` lets Windows show its "allow
    /// Kyra to read notifications?" prompt when the user hasn't decided yet; background
    /// checks pass false, so the prompt only ever follows the user's own request.
    fn notifications(&self, _ask: bool) -> Result<Vec<Notice>, String> {
        Err("Reading notifications needs Windows.".into())
    }

    /// Whether someone is at the PC (for proactive suggestions).
    fn presence(&self) -> Presence {
        Presence::default()
    }

    /// Whether Kyra starts when you sign in to Windows (for the dashboard's switch).
    fn starts_with_windows(&self) -> bool {
        false
    }

    /// The title of the page in the Chrome window you used last, if one is open. Open Browser
    /// Use lists tabs without saying which window is in front; this tells them apart.
    fn chrome_page_title(&self) -> Option<String> {
        None
    }
}

/// Processes and downloads, the parts of [`Hands::sense`] that need no Windows API.
pub fn sense_portable(needs: &kyra_routines::Needs) -> kyra_routines::Snapshot {
    use kyra_routines::probe;
    kyra_routines::Snapshot {
        processes: needs.processes.then(probe::process_names).flatten(),
        downloading: needs
            .downloads
            .then(|| probe::downloads_dir().and_then(|d| probe::downloading(&d)))
            .flatten(),
        battery: None,
        wifi: None,
    }
}

/// Moves a start-with-Windows entry made under the old name (Kayra) to Kyra.
#[cfg(windows)]
pub fn migrate_startup_name() -> bool {
    win::startup::migrate_old_name()
}

/// Switches starting with Windows on, the first time Kyra runs. `marker` remembers it was done.
#[cfg(windows)]
pub fn enable_startup_by_default(marker: &std::path::Path) -> bool {
    win::startup::enable_by_default(marker)
}

/// Points the start-with-Windows entry at this kyra.exe when the one it names is gone.
#[cfg(windows)]
pub fn repair_startup() -> bool {
    win::startup::repair()
}

/// True when Kyra starts with Windows (for the tray's check mark).
#[cfg(windows)]
pub fn startup_enabled() -> bool {
    win::startup::enabled()
}

/// The real Windows hands, using `catalogue` for known app names.
#[cfg(windows)]
pub fn native(catalogue: Vec<AppEntry>) -> Box<dyn Hands> {
    Box::new(win::WinHands::new(catalogue))
}
