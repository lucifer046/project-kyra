//! The real hands, on native Windows APIs. Every function here is blocking and is called from
//! a blocking worker thread by the core.

mod apps;
mod audio;
mod display;
mod info;
mod input;
mod notices;
mod power;
mod radio;
mod screen;
mod screen_read;
pub(crate) mod startup;
mod util;
mod windows_ctl;

use crate::{Hands, Outcome, UndoOp};
use kyra_policy::{Action, ActionResult};

pub struct WinHands {
    apps: apps::AppIndex,
}

impl WinHands {
    pub fn new(catalogue: Vec<crate::AppEntry>) -> Self {
        Self {
            apps: apps::AppIndex::new(catalogue),
        }
    }
}

fn level(action: &Action, key: &str) -> Option<i64> {
    action.get(key).and_then(|v| v.parse::<i64>().ok())
}

impl Hands for WinHands {
    fn execute(&self, action: &Action) -> Outcome {
        let target = action.target.as_deref().unwrap_or("");
        match action.key().as_str() {
            "app.open" => self.apps.open(target),
            "app.close" => self.apps.close(target),
            "browser.open_site" => apps::open_site(target, action.get("name").unwrap_or(target)),
            "media.set_volume" => audio::set_volume(level(action, "level").unwrap_or(50)),
            "media.volume_step" => audio::step_volume(level(action, "delta").unwrap_or(10)),
            "media.mute" => audio::set_mute(true),
            "media.unmute" => audio::set_mute(false),
            "media.play_pause" => input::media_key(input::MediaKey::PlayPause),
            "media.next" => input::media_key(input::MediaKey::Next),
            "media.previous" => input::media_key(input::MediaKey::Previous),
            "info.volume" => audio::describe_volume().into(),
            "screen.brightness_set" => {
                display::set_brightness(level(action, "level").unwrap_or(50))
            }
            "screen.brightness_step" => {
                display::step_brightness(level(action, "delta").unwrap_or(10))
            }
            "screen.screenshot" => screen::screenshot().into(),
            "screen.read" => screen_read::read().into(),
            "kyra.startup_on" => startup::set(true).into(),
            "kyra.startup_off" => startup::set(false).into(),
            "kyra.startup_status" => startup::status().into(),
            "file.open_report" => apps::open_report(target),
            "dev.coding_session" => apps::coding_session(target),
            "mouse.click_text" => screen_read::click(target).into(),
            "window.snap" => windows_ctl::snap(action.get("side").unwrap_or("left")),
            "window.minimize" => windows_ctl::minimize(),
            "window.maximize" => windows_ctl::maximize(),
            "window.restore" => windows_ctl::restore(),
            "window.close" => windows_ctl::close_current(),
            "window.close_all" => windows_ctl::close_all().into(),
            "window.show_desktop" => input::hotkey("win+d").into(),
            "keyboard.hotkey" => input::hotkey(action.get("keys").unwrap_or("")).into(),
            "keyboard.type" => input::type_text(action.get("text").unwrap_or("")).into(),
            "info.battery" => info::battery().into(),
            "info.system" => info::system().into(),
            "system.lock" => power::lock().into(),
            "system.shutdown" => power::shutdown(false),
            "system.restart" => power::shutdown(true),
            "system.sign_out" => power::sign_out().into(),
            "system.sleep" => power::sleep().into(),
            "system.wifi_off" => radio::set_wifi(false),
            "system.wifi_on" => radio::set_wifi(true),
            other => {
                tracing::warn!(action = other, "no Windows handler");
                ActionResult::unsupported("I can't do that one yet.").into()
            }
        }
    }

    fn notifications(&self, ask: bool) -> Result<Vec<crate::Notice>, String> {
        notices::notifications(ask)
    }

    fn presence(&self) -> crate::Presence {
        notices::presence()
    }

    fn starts_with_windows(&self) -> bool {
        startup::enabled()
    }

    fn chrome_page_title(&self) -> Option<String> {
        windows_ctl::chrome_page_title()
    }

    fn sense(&self, needs: &kyra_routines::Needs) -> kyra_routines::Snapshot {
        let mut snap = crate::sense_portable(needs);
        if needs.battery {
            snap.battery = info::battery_level();
        }
        if needs.wifi {
            snap.wifi = radio::wifi_network();
        }
        snap
    }

    fn undo(&self, op: &UndoOp) -> ActionResult {
        let result = match op {
            UndoOp::SetVolume { level } => audio::set_volume(i64::from(*level)).result,
            UndoOp::SetMute { muted } => audio::set_mute(*muted).result,
            UndoOp::SetBrightness { level } => display::set_brightness(i64::from(*level)).result,
            UndoOp::RestoreWindow { hwnd, placement } => {
                windows_ctl::restore_placement(*hwnd, placement)
            }
            UndoOp::Reopen { name, path } => self.apps.reopen(name, path.as_deref()),
            UndoOp::AbortShutdown => power::abort_shutdown(),
            UndoOp::SetWifi { on } => radio::set_wifi(*on).result,
        };
        if result.is_ok() {
            ActionResult::ok(format!("Done, {}.", op.describe()))
        } else {
            result
        }
    }
}
