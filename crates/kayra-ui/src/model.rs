//! Platform-independent pieces of the UI: settings, paths, formatting. Tested on any OS.

use serde::Deserialize;
use std::path::PathBuf;

/// The parts of `%APPDATA%\Kayra\config.toml` the UI reads. Kept minimal on purpose: the UI
/// must not depend on the core crates. Unknown fields are ignored.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub ui: UiPart,
    pub hotkeys: HotkeysPart,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct UiPart {
    pub orb: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct HotkeysPart {
    pub push_to_talk: String,
    pub stop: String,
    pub command_bar: String,
    pub dashboard: String,
}

impl Default for UiPart {
    fn default() -> Self {
        Self { orb: true }
    }
}

impl Default for HotkeysPart {
    fn default() -> Self {
        Self {
            push_to_talk: "Ctrl+Alt+K".into(),
            stop: "Ctrl+Period".into(),
            command_bar: "Alt+K".into(),
            dashboard: "Ctrl+Alt+Space".into(),
        }
    }
}

/// Same locations as the core's `Paths` (kayra-core/src/config.rs). Keep the two in step.
pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Kayra")
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Kayra")
}

impl UiConfig {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(config_dir().join("config.toml")).unwrap_or_default())
    }

    pub fn parse(text: &str) -> Self {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn hotkeys_text(&self) -> String {
        let h = &self.hotkeys;
        format!(
            "Talk: {}\nStop talking: {}\nCommand bar: {}\nDashboard: {}",
            h.push_to_talk, h.stop, h.command_bar, h.dashboard
        )
    }
}

/// "14:05" today, "23 Dec 14:05" on other days, from a Unix time.
pub fn short_time(at_unix: i64, now_unix: i64) -> String {
    use chrono::{Local, TimeZone};
    let (Some(at), Some(now)) = (
        Local.timestamp_opt(at_unix, 0).single(),
        Local.timestamp_opt(now_unix, 0).single(),
    ) else {
        return String::new();
    };
    if at.date_naive() == now.date_naive() {
        at.format("%H:%M").to_string()
    } else {
        at.format("%-d %b %H:%M").to_string()
    }
}

/// Which surface a `--show` argument names.
pub fn parse_show(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == "--show")?;
    let what = args.get(i + 1)?.to_lowercase();
    matches!(what.as_str(), "orb" | "bar" | "dashboard").then_some(what)
}

/// The starter file written when you first open "my apps and sites".
/// Written to `routines.toml` the first time you open it from the Routines page.
pub const ROUTINES_TEMPLATE: &str = r#"# Kayra routines. Ask Kayra to make one ("every weekday at 9, open Outlook"), or write it
# here: Kayra reloads this file within a few seconds. Format: docs/routines.md
#
# [[routine]]
# name = "Morning"
# trigger = { kind = "time", at = "09:00", days = ["mon", "tue", "wed", "thu", "fri"] }
#
# [[routine.steps]]
# kind = "command"
# text = "open outlook"
#
# [[routine.steps]]
# kind = "say"
# text = "Good morning."
"#;

pub const CATALOG_TEMPLATE: &str = "# Your own apps and websites for Kayra. Same shape as the built-in list:\n\
# https://github.com/lucifer046/project-kayra/blob/rust-rebuild/crates/kayra-core/data/catalog.toml\n\
# Restart Kayra after editing.\n\n\
# [[app]]\n# names = [\"obs\", \"obs studio\"]\n# display = \"OBS Studio\"\n# launch = 'C:\\Program Files\\obs-studio\\bin\\64bit\\obs64.exe'\n# processes = [\"obs64.exe\"]\n\n\
# [[site]]\n# names = [\"my portal\"]\n# url = \"https://example.com\"\n";

/// Keeps the conversation view bounded.
pub const CHAT_LIMIT: usize = 200;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses_partially() {
        let c = UiConfig::parse(
            "[ui]\norb = false\n[hotkeys]\nstop = \"Ctrl+Shift+S\"\n[voice]\nrate = 1.2\n",
        );
        assert!(!c.ui.orb);
        assert_eq!(c.hotkeys.stop, "Ctrl+Shift+S");
        assert_eq!(c.hotkeys.command_bar, "Alt+K");
        assert_eq!(UiConfig::parse("not toml at all ["), UiConfig::default());
    }

    #[test]
    fn show_argument() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse_show(&args(&["kayra-ui", "--show", "Dashboard"])),
            Some("dashboard".into())
        );
        assert_eq!(parse_show(&args(&["kayra-ui", "--show", "nonsense"])), None);
        assert_eq!(parse_show(&args(&["kayra-ui"])), None);
    }

    #[test]
    fn times_are_short() {
        let now = 1_766_550_000;
        assert_eq!(short_time(now, now).len(), 5);
        assert!(short_time(now - 3 * 86_400, now).len() > 5);
    }

    #[test]
    fn catalog_template_is_valid_toml() {
        assert!(toml::from_str::<toml::Value>(CATALOG_TEMPLATE).is_ok());
    }
}
