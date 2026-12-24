//! Backups: "back up my Kayra data" and "restore my last backup".
//!
//! A backup is a folder in `%LOCALAPPDATA%\Kayra\backups\<date time>\` holding a consistent
//! copy of `kayra.db` (memory, the action log, undo) and copies of `config.toml`,
//! `catalog.toml` and `routines.toml`. The newest 10 are kept. Restoring asks first, makes a
//! safety backup of the current state, then puts everything back while Kayra runs. Routines
//! reload by themselves; settings need a restart.

use crate::Core;
use kayra_policy::{Action, ActionResult};
use std::path::{Path, PathBuf};

/// Backups kept; older ones are deleted after each new backup.
pub const KEEP: usize = 10;
const FILES: &[&str] = &[
    "config.toml",
    "catalog.toml",
    "routines.toml",
    "recipes.toml",
];

fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// Backup folders, newest first.
pub(crate) fn list(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(backups_dir(data_dir)) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("kayra.db").exists())
        .collect();
    dirs.sort();
    dirs.reverse();
    dirs
}

fn name_of(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// "2026-12-24_093005" -> "24 December at 09:30".
fn spoken_name(name: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(
        name.trim_end_matches("-before-restore"),
        "%Y-%m-%d_%H%M%S",
    )
    .map(|t| t.format("%-d %B at %H:%M").to_string())
    .unwrap_or_else(|_| name.to_owned())
}

impl Core {
    fn backup_now(&self, suffix: &str) -> Result<PathBuf, String> {
        let paths = self
            .paths
            .get()
            .ok_or("Kayra doesn't know its folders yet")?;
        let mut name = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
        name.push_str(suffix);
        let dir = backups_dir(&paths.data_dir).join(&name);
        if dir.exists() {
            return Err("a backup was made a moment ago".into());
        }
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        self.store
            .lock()
            .expect("store")
            .backup_to(&dir.join("kayra.db"))
            .map_err(|e| e.to_string())?;
        for file in FILES {
            let from = paths.config_dir.join(file);
            if from.exists() {
                std::fs::copy(&from, dir.join(file)).map_err(|e| e.to_string())?;
            }
        }
        for old in list(&paths.data_dir).into_iter().skip(KEEP) {
            let _ = std::fs::remove_dir_all(old);
        }
        Ok(dir)
    }

    pub(crate) fn run_backup_action(&self, action: &Action) -> ActionResult {
        let Some(paths) = self.paths.get().cloned() else {
            return ActionResult::failed("Kayra doesn't know its folders yet.");
        };
        match action.verb.as_str() {
            "create" => match self.backup_now("") {
                Ok(_) => ActionResult::ok(
                    "Backed up your settings, routines, app list and everything I remember.",
                ),
                Err(e) => ActionResult::failed(format!("I couldn't back up: {e}.")),
            },
            "list" => {
                let all = list(&paths.data_dir);
                if all.is_empty() {
                    return ActionResult::ok(
                        "You have no backups yet. Say \"back up my Kayra data\" to make one.",
                    );
                }
                let names: Vec<String> = all
                    .iter()
                    .take(5)
                    .map(|d| spoken_name(&name_of(d)))
                    .collect();
                ActionResult::ok(format!(
                    "You have {} backup{}. The newest: {}.",
                    all.len(),
                    if all.len() == 1 { "" } else { "s" },
                    names.join(", ")
                ))
            }
            "restore" => {
                let wanted = action.target.as_deref().unwrap_or("latest");
                let all = list(&paths.data_dir);
                let chosen = if wanted == "latest" {
                    // The newest one you made, not a safety copy from an earlier restore.
                    all.iter()
                        .find(|d| !name_of(d).ends_with("-before-restore"))
                        .or(all.first())
                        .cloned()
                } else {
                    all.iter().find(|d| name_of(d) == wanted).cloned()
                };
                let Some(dir) = chosen else {
                    return ActionResult::not_found("There's no backup to restore.");
                };
                if let Err(e) = self.backup_now("-before-restore") {
                    return ActionResult::failed(format!(
                        "I didn't restore, because I couldn't save the current state first: {e}."
                    ));
                }
                if let Err(e) = self
                    .store
                    .lock()
                    .expect("store")
                    .restore_from(&dir.join("kayra.db"))
                {
                    return ActionResult::failed(format!("I couldn't restore the database: {e}."));
                }
                for file in FILES {
                    let from = dir.join(file);
                    let to = paths.config_dir.join(file);
                    if from.exists() {
                        let _ = std::fs::copy(&from, &to);
                    } else if file == &"routines.toml" && to.exists() {
                        // No routines then: none now.
                        let _ = std::fs::remove_file(&to);
                    }
                }
                ActionResult::ok(format!(
                    "Restored the backup from {}. Your routines and memory are back now; restart Kayra to use the restored settings.",
                    spoken_name(&name_of(&dir))
                ))
            }
            other => ActionResult::failed(format!("Kayra has no backup action called {other}.")),
        }
    }
}
