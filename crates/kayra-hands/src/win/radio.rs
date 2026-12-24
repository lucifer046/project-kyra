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

/// The Wi-Fi network the PC is on, for routines' Wi-Fi triggers: `Some(None)` when not on
/// Wi-Fi, `None` when it can't be read. Uses `netsh wlan show interfaces`, which needs no
/// location permission for the SSID on an interface the user is connected to.
pub fn wifi_network() -> Option<Option<String>> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()?;
    if !out.status.success() {
        return Some(None); // no wireless service or adapter
    }
    Some(parse_ssid(&String::from_utf8_lossy(&out.stdout)))
}

/// The value of the "SSID" line (not "BSSID") of netsh's output.
pub(crate) fn parse_ssid(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "SSID")
            .then(|| value.trim().to_owned())
            .filter(|v| !v.is_empty())
    })
}
