//! Wi-Fi on and off through the WinRT radio API (Windows.Devices.Radios).

use crate::{Outcome, UndoOp};
use kayra_policy::ActionResult;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

fn run(on: bool) -> windows::core::Result<Option<bool>> {
    let access = Radio::RequestAccessAsync()?.join()?;
    if access != RadioAccessStatus::Allowed {
        return Ok(None);
    }
    let radios = Radio::GetRadiosAsync()?.join()?;
    let mut was_on = None;
    for radio in radios {
        if radio.Kind()? == RadioKind::WiFi {
            was_on = Some(radio.State()? == RadioState::On);
            let state = if on { RadioState::On } else { RadioState::Off };
            radio.SetStateAsync(state)?.join()?;
        }
    }
    Ok(was_on)
}

pub fn set_wifi(on: bool) -> Outcome {
    match run(on) {
        Ok(Some(was_on)) => Outcome::undoable(
            ActionResult::ok(if on { "Wi-Fi is on." } else { "Wi-Fi is off." }),
            UndoOp::SetWifi { on: was_on },
        ),
        Ok(None) => ActionResult::failed(
            "Windows didn't let me change Wi-Fi. Check Settings, Privacy, Radios.",
        )
        .into(),
        Err(e) => {
            tracing::warn!(error = %e, "wifi radio");
            ActionResult::failed("I couldn't find a Wi-Fi adapter to switch.").into()
        }
    }
}
