use crate::{Hands, Outcome, UndoOp};
use kayra_policy::{Action, ActionResult};
use std::sync::Mutex;

/// Records every action and undo, and simulates volume so undo can be tested. Used by the
/// core's tests and by non-Windows builds.
#[derive(Debug, Default)]
pub struct FakeHands {
    pub log: Mutex<Vec<String>>,
    volume: Mutex<u32>,
    /// What [`Hands::sense`] reports, set by tests of routines.
    pub snapshot: Mutex<kayra_routines::Snapshot>,
    /// What [`Hands::notifications`] returns, set by tests of the inbox.
    pub notices: Mutex<Vec<crate::Notice>>,
    /// What [`Hands::presence`] returns.
    pub presence: Mutex<crate::Presence>,
}

impl FakeHands {
    pub fn new() -> Self {
        Self {
            log: Mutex::new(Vec::new()),
            volume: Mutex::new(50),
            snapshot: Mutex::new(kayra_routines::Snapshot::default()),
            notices: Mutex::new(Vec::new()),
            presence: Mutex::new(crate::Presence::default()),
        }
    }

    pub fn volume(&self) -> u32 {
        *self.volume.lock().expect("fake volume")
    }

    pub fn entries(&self) -> Vec<String> {
        self.log.lock().expect("fake log").clone()
    }
}

impl Hands for FakeHands {
    fn execute(&self, action: &Action) -> Outcome {
        self.log.lock().expect("fake log").push(action.to_string());
        match action.key().as_str() {
            "media.set_volume" => {
                let new: u32 = action
                    .get("level")
                    .and_then(|l| l.parse().ok())
                    .unwrap_or(0);
                let mut v = self.volume.lock().expect("fake volume");
                let old = *v;
                *v = new;
                Outcome::undoable(
                    ActionResult::ok(format!("Volume set to {new} percent.")),
                    UndoOp::SetVolume { level: old },
                )
            }
            "app.open" => Outcome::done(ActionResult::ok(format!(
                "Opening {}.",
                action.target.as_deref().unwrap_or("it")
            ))),
            "file.open_report" => Outcome::done(ActionResult::ok("Opened the report.")),
            "kayra.open_extension_folder" => Outcome::done(ActionResult::ok("Opened the folder.")),
            "screen.read" => Outcome::done(ActionResult::ok(
                "Window: Save As (notepad.exe)\ntext: The file could not be saved: access is denied.\nbutton: OK",
            )),
            "mouse.click_text" => Outcome::done(ActionResult::ok(format!(
                "Clicked {}.",
                action.target.as_deref().unwrap_or("it")
            ))),
            _ => Outcome::done(ActionResult::ok("Done.")),
        }
    }

    fn notifications(&self, _ask: bool) -> Result<Vec<crate::Notice>, String> {
        Ok(self.notices.lock().expect("fake notices").clone())
    }

    fn presence(&self) -> crate::Presence {
        *self.presence.lock().expect("fake presence")
    }

    fn sense(&self, _needs: &kayra_routines::Needs) -> kayra_routines::Snapshot {
        self.snapshot.lock().expect("fake snapshot").clone()
    }

    fn undo(&self, op: &UndoOp) -> ActionResult {
        self.log
            .lock()
            .expect("fake log")
            .push(format!("undo {op:?}"));
        if let UndoOp::SetVolume { level } = op {
            *self.volume.lock().expect("fake volume") = *level;
        }
        ActionResult::ok(format!("Done, {}.", op.describe()))
    }
}
