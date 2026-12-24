//! Master volume and mute through Core Audio (IAudioEndpointVolume).

use super::util::com;
use crate::{Outcome, UndoOp};
use kayra_policy::ActionResult;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    com();
    // SAFETY: standard Core Audio activation on the default render device.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
    }
}

fn current(ep: &IAudioEndpointVolume) -> windows::core::Result<u32> {
    // SAFETY: reading a float from a live COM interface.
    let scalar = unsafe { ep.GetMasterVolumeLevelScalar()? };
    Ok((scalar * 100.0).round() as u32)
}

pub fn set_volume(level: i64) -> Outcome {
    let level = level.clamp(0, 100) as u32;
    let run = || -> windows::core::Result<u32> {
        let ep = endpoint()?;
        let old = current(&ep)?;
        // SAFETY: setting a scalar in 0..=1 on a live interface; null event context.
        unsafe {
            ep.SetMasterVolumeLevelScalar(level as f32 / 100.0, std::ptr::null())?;
            if level > 0 && ep.GetMute()?.as_bool() {
                ep.SetMute(false, std::ptr::null())?;
            }
        }
        Ok(old)
    };
    match run() {
        Ok(old) => Outcome::undoable(
            ActionResult::ok(format!("Volume set to {level} percent.")),
            UndoOp::SetVolume { level: old },
        ),
        Err(e) => {
            tracing::warn!(error = %e, "set volume failed");
            ActionResult::failed(
                "I couldn't change the volume. Is a speaker or headphone connected?",
            )
            .into()
        }
    }
}

pub fn step_volume(delta: i64) -> Outcome {
    match endpoint().and_then(|ep| current(&ep)) {
        Ok(now) => set_volume(i64::from(now) + delta),
        Err(e) => {
            tracing::warn!(error = %e, "read volume failed");
            ActionResult::failed("I couldn't read the volume.").into()
        }
    }
}

pub fn set_mute(muted: bool) -> Outcome {
    let run = || -> windows::core::Result<bool> {
        let ep = endpoint()?;
        // SAFETY: toggling mute on a live interface; null event context.
        unsafe {
            let was = ep.GetMute()?.as_bool();
            ep.SetMute(muted, std::ptr::null())?;
            Ok(was)
        }
    };
    match run() {
        Ok(was) => Outcome::undoable(
            ActionResult::ok(if muted { "Muted." } else { "Sound is back on." }),
            UndoOp::SetMute { muted: was },
        ),
        Err(e) => {
            tracing::warn!(error = %e, "mute failed");
            ActionResult::failed("I couldn't change the mute setting.").into()
        }
    }
}

pub fn describe_volume() -> ActionResult {
    let run = || -> windows::core::Result<(u32, bool)> {
        let ep = endpoint()?;
        // SAFETY: read-only calls on a live interface.
        let muted = unsafe { ep.GetMute()?.as_bool() };
        Ok((current(&ep)?, muted))
    };
    match run() {
        Ok((level, true)) => ActionResult::ok(format!("Volume is at {level} percent, but muted.")),
        Ok((level, false)) => ActionResult::ok(format!("Volume is at {level} percent.")),
        Err(_) => ActionResult::failed("I couldn't read the volume."),
    }
}
