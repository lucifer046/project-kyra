//! `%APPDATA%\Kyra\config.toml`: readable, hand-editable, every field optional.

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
    /// Open a console window for typed commands in the installed (windowed) Kyra. Builds run
    /// from a terminal always read typed commands there; the command bar (Alt+K) is the usual way.
    pub console: bool,
    /// Which AI answers what the router doesn't know: Claude, Codex, Freebuff or a custom CLI.
    pub brain: kyra_brain::BrainSettings,
    /// Wake words, stop words, voice, speaking rate and timing. See kyra-voice.
    pub voice: kyra_voice::VoiceSettings,
    pub ui: UiSettings,
    /// The Chrome bridge (port, extra extension IDs). See kyra-bridge.
    pub browser: kyra_bridge::BridgeSettings,
    /// Research reports: model, time limit and folder. See kyra-brain's research.rs.
    pub research: kyra_brain::ResearchSettings,
    /// Update checks against GitHub releases. See kyra-update.
    pub updates: kyra_update::UpdateSettings,
    /// Proactive suggestions: how many, when, and which kinds. See proactive.rs.
    pub suggestions: crate::proactive::SuggestionSettings,
}

/// `[ui]`: what kyra-ui.exe shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Show the floating orb when Kyra starts. Turning it off means the UI process only runs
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
            assistant_name: "Kyra".into(),
            hotkeys: Hotkeys::default(),
            confirm_seconds: 60,
            console: false,
            brain: kyra_brain::BrainSettings::default(),
            voice: kyra_voice::VoiceSettings::default(),
            ui: UiSettings::default(),
            browser: kyra_bridge::BridgeSettings::default(),
            research: kyra_brain::ResearchSettings::default(),
            updates: kyra_update::UpdateSettings::default(),
            suggestions: crate::proactive::SuggestionSettings::default(),
        }
    }
}

impl Config {
    /// Reads the file, or returns defaults when it is missing. A broken file is reported and
    /// defaults are used, so a typo never stops Kyra from starting.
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

/// Where Kyra keeps its files.
#[derive(Debug, Clone)]
pub struct Paths {
    /// `%APPDATA%\Kyra`: config.
    pub config_dir: PathBuf,
    /// `%LOCALAPPDATA%\Kyra`: database, logs, brain folder.
    pub data_dir: PathBuf,
}

impl Paths {
    pub fn detect() -> Self {
        let roaming = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
        let local = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
        Self {
            config_dir: roaming.join("Kyra"),
            data_dir: local.join("Kyra"),
        }
    }

    /// Kyra was called Kayra until 2026-12-24. On the first start after the rename, moves
    /// `%APPDATA%\Kayra` and `%LOCALAPPDATA%\Kayra` (and `Documents\Kayra Reports`) to their
    /// Kyra names, renames the database, and changes the old name in config.toml and
    /// routines.toml (wake words, phrases). Does nothing once a Kyra folder exists. Returns
    /// what moved, for the log and one spoken line.
    pub fn migrate_from_kayra(&self) -> Vec<String> {
        let mut moved = Vec::new();
        let pairs = [
            (
                self.config_dir.with_file_name("Kayra"),
                self.config_dir.clone(),
            ),
            (self.data_dir.with_file_name("Kayra"), self.data_dir.clone()),
        ];
        for (old, new) in pairs {
            if old != new && old.is_dir() && !new.exists() && std::fs::rename(&old, &new).is_ok() {
                moved.push(new.display().to_string());
            }
        }
        if moved.is_empty() {
            return moved;
        }
        for ext in ["", "-wal", "-shm"] {
            let old = self.data_dir.join(format!("kayra.db{ext}"));
            let new = self.data_dir.join(format!("kyra.db{ext}"));
            if old.exists() && !new.exists() {
                let _ = std::fs::rename(old, new);
            }
        }
        for file in [self.config_file(), self.routines_file()] {
            if let Ok(text) = std::fs::read_to_string(&file) {
                let renamed = text.replace("Kayra", "Kyra").replace("kayra", "kyra");
                if renamed != text {
                    let _ = std::fs::write(&file, renamed);
                }
            }
        }
        if let Some(docs) = dirs::document_dir() {
            let (old, new) = (docs.join("Kayra Reports"), docs.join("Kyra Reports"));
            if old.is_dir() && !new.exists() && std::fs::rename(&old, &new).is_ok() {
                moved.push(new.display().to_string());
            }
        }
        moved
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
    /// `%APPDATA%\Kyra\routines.toml`: your routines, hand-editable.
    pub fn routines_file(&self) -> PathBuf {
        self.config_dir.join("routines.toml")
    }
    /// `%APPDATA%\Kyra\recipes.toml`: saved page recipes, hand-editable.
    pub fn recipes_file(&self) -> PathBuf {
        self.config_dir.join("recipes.toml")
    }
    pub fn database(&self) -> PathBuf {
        self.data_dir.join("kyra.db")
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
    fn old_kayra_folders_move_once() {
        let root = std::env::temp_dir().join(format!("kyra-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (roaming, local) = (root.join("roaming"), root.join("local"));
        std::fs::create_dir_all(roaming.join("Kayra")).unwrap();
        std::fs::create_dir_all(local.join("Kayra")).unwrap();
        std::fs::write(
            roaming.join("Kayra").join("config.toml"),
            "assistant_name = \"Kayra\"\n[voice]\nwake_words = [\"hey kayra\"]\n",
        )
        .unwrap();
        std::fs::write(local.join("Kayra").join("kayra.db"), "db").unwrap();
        let paths = Paths {
            config_dir: roaming.join("Kyra"),
            data_dir: local.join("Kyra"),
        };
        let moved = paths.migrate_from_kayra();
        assert!(moved.len() >= 2, "{moved:?}");
        let config = std::fs::read_to_string(paths.config_file()).unwrap();
        assert!(config.contains("assistant_name = \"Kyra\""), "{config}");
        assert!(config.contains("hey kyra"), "{config}");
        assert!(paths.database().exists());
        assert!(!roaming.join("Kayra").exists());
        assert!(paths.migrate_from_kayra().is_empty(), "only once");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn broken_file_falls_back() {
        let dir = std::env::temp_dir().join(format!("kyra-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "assistant_name = ").unwrap();
        let (c, err) = Config::load(&path);
        assert_eq!(c, Config::default());
        assert!(err.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
