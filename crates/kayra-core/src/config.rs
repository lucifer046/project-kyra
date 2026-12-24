//! `%APPDATA%\Kayra\config.toml`: readable, hand-editable, every field optional.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// What you call the assistant. Lifecycle words and the power rule follow it.
    pub assistant_name: String,
    pub hotkeys: Hotkeys,
    /// Seconds a "should I go ahead?" stays answerable.
    pub confirm_seconds: u64,
    /// Open a console window for typed commands in the installed (windowed) Kayra. Builds run
    /// from a terminal always read typed commands there; the command bar (Alt+K) is the usual way.
    pub console: bool,
    /// Which AI answers what the router doesn't know: Claude, Codex, Freebuff or a custom CLI.
    pub brain: kayra_brain::BrainSettings,
    /// Wake words, stop words, voice, speaking rate and timing. See kayra-voice.
    pub voice: kayra_voice::VoiceSettings,
    pub ui: UiSettings,
    /// The Chrome bridge (port, extra extension IDs). See kayra-bridge.
    pub browser: kayra_bridge::BridgeSettings,
    /// Research reports: model, time limit and folder. See kayra-brain's research.rs.
    pub research: kayra_brain::ResearchSettings,
    /// Update checks against GitHub releases. See kayra-update.
    pub updates: kayra_update::UpdateSettings,
    /// Proactive suggestions: how many, when, and which kinds. See proactive.rs.
    pub suggestions: crate::proactive::SuggestionSettings,
}

/// `[ui]`: what kayra-ui.exe shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Show the floating orb when Kayra starts. Turning it off means the UI process only runs
    /// while the dashboard or command bar is open.
    pub orb: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self { orb: true }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub push_to_talk: String,
    pub stop: String,
    pub command_bar: String,
    pub dashboard: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            push_to_talk: "Ctrl+Alt+K".into(),
            stop: "Ctrl+Period".into(),
            command_bar: "Alt+K".into(),
            dashboard: "Ctrl+Alt+Space".into(),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            assistant_name: "Kayra".into(),
            hotkeys: Hotkeys::default(),
            confirm_seconds: 60,
            console: false,
            brain: kayra_brain::BrainSettings::default(),
            voice: kayra_voice::VoiceSettings::default(),
            ui: UiSettings::default(),
            browser: kayra_bridge::BridgeSettings::default(),
            research: kayra_brain::ResearchSettings::default(),
            updates: kayra_update::UpdateSettings::default(),
            suggestions: crate::proactive::SuggestionSettings::default(),
        }
    }
}

impl Config {
    /// Reads the file, or returns defaults when it is missing. A broken file is reported and
    /// defaults are used, so a typo never stops Kayra from starting.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(c) => (c, None),
                Err(e) => (Self::default(), Some(format!("{}: {e}", path.display()))),
            },
            Err(_) => (Self::default(), None),
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// Where Kayra keeps its files.
#[derive(Debug, Clone)]
pub struct Paths {
    /// `%APPDATA%\Kayra`: config.
    pub config_dir: PathBuf,
    /// `%LOCALAPPDATA%\Kayra`: database, logs, brain folder.
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn detect() -> Self {
        let roaming = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
        let local = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
        Self {
            config_dir: roaming.join("Kayra"),
            data_dir: local.join("Kayra"),
        }
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
    /// `%APPDATA%\Kayra\routines.toml`: your routines, hand-editable.
    pub fn routines_file(&self) -> PathBuf {
        self.config_dir.join("routines.toml")
    }
    /// `%APPDATA%\Kayra\recipes.toml`: saved page recipes, hand-editable.
    pub fn recipes_file(&self) -> PathBuf {
        self.config_dir.join("recipes.toml")
    }
    pub fn database(&self) -> PathBuf {
        self.data_dir.join("kayra.db")
    }
    pub fn logs(&self) -> PathBuf {
        self.data_dir.join("logs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_files_fill_in_defaults() {
        let c: Config =
            toml::from_str("assistant_name = \"Vega\"\n[hotkeys]\nstop = \"Ctrl+Shift+S\"")
                .unwrap();
        assert_eq!(c.assistant_name, "Vega");
        assert_eq!(c.hotkeys.stop, "Ctrl+Shift+S");
        assert_eq!(c.hotkeys.push_to_talk, "Ctrl+Alt+K");
        assert_eq!(c.confirm_seconds, 60);
    }

    #[test]
    fn broken_file_falls_back() {
        let dir = std::env::temp_dir().join(format!("kayra-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "assistant_name = ").unwrap();
        let (c, err) = Config::load(&path);
        assert_eq!(c, Config::default());
        assert!(err.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
