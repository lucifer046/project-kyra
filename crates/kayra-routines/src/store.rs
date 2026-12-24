//! Reading and writing `routines.toml`.
//!
//! The file is yours to edit by hand: Kayra notices changes on its next look (every few
//! seconds). Before every write the previous file is copied to `routines.toml.bak`. If the
//! file has a mistake, Kayra runs no routines from it and refuses to overwrite it until it is
//! fixed, so a typo never costs you your routines.

use crate::model::{Routine, RoutineFile};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Default)]
pub struct RoutineStore {
    path: Option<PathBuf>,
    routines: Vec<Routine>,
    modified: Option<SystemTime>,
    error: Option<String>,
}

const HEADER: &str =
    "# Kayra routines. Ask Kayra to make one (\"every weekday at 9, open Outlook\"),
# or edit this file by hand: Kayra reloads it within a few seconds. Format: docs/routines.md
";

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl RoutineStore {
    /// Routines kept in memory only (tests, or no config folder).
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Opens (or will create) the file at `path`.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let mut store = Self {
            path: Some(path.into()),
            ..Default::default()
        };
        store.load();
        store
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The mistake in the file, if it has one.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn load(&mut self) {
        let Some(path) = &self.path else { return };
        self.modified = modified(path);
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.routines.clear();
                self.error = None;
                return;
            }
            Err(e) => {
                self.error = Some(format!("{}: {e}", path.display()));
                return;
            }
        };
        let parsed = toml::from_str::<RoutineFile>(&text)
            .map_err(|e| e.to_string())
            .and_then(|f| {
                f.routines
                    .into_iter()
                    .map(Routine::validated)
                    .collect::<Result<Vec<_>, _>>()
            });
        match parsed {
            Ok(routines) => {
                self.routines = routines;
                self.error = None;
            }
            Err(e) => {
                tracing::warn!(error = %e, "routines.toml has a mistake");
                self.routines.clear();
                self.error = Some(format!("{}: {e}", path.display()));
            }
        }
    }

    /// Reloads the file if it changed on disk. Returns true if it did.
    pub fn reload_if_changed(&mut self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        if modified(path) == self.modified {
            return false;
        }
        self.load();
        true
    }

    pub fn list(&self) -> &[Routine] {
        &self.routines
    }

    pub fn find(&self, name: &str) -> Option<&Routine> {
        let name = name.trim();
        self.routines
            .iter()
            .find(|r| r.name.eq_ignore_ascii_case(name))
    }

    fn save(&mut self) -> Result<(), String> {
        if let Some(e) = &self.error {
            return Err(format!(
                "routines.toml has a mistake, so I won't overwrite it: {e}"
            ));
        }
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let file = RoutineFile {
            routines: self.routines.clone(),
        };
        let body = toml::to_string(&file).map_err(|e| e.to_string())?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if path.exists() {
            let _ = std::fs::copy(&path, path.with_extension("toml.bak"));
        }
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, format!("{HEADER}\n{body}")).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        self.modified = modified(&path);
        Ok(())
    }

    /// Adds a routine, or replaces the one with the same name. Returns true if it replaced one.
    pub fn upsert(&mut self, routine: Routine) -> Result<bool, String> {
        let routine = routine.validated()?;
        let replaced = match self
            .routines
            .iter_mut()
            .find(|r| r.name.eq_ignore_ascii_case(&routine.name))
        {
            Some(slot) => {
                *slot = routine;
                true
            }
            None => {
                self.routines.push(routine);
                false
            }
        };
        self.save()?;
        Ok(replaced)
    }

    pub fn remove(&mut self, name: &str) -> Result<Routine, String> {
        let index = self
            .routines
            .iter()
            .position(|r| r.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("there's no routine called {name}"))?;
        let removed = self.routines.remove(index);
        self.save()?;
        Ok(removed)
    }

    pub fn set_enabled(&mut self, name: &str, enabled: bool) -> Result<(), String> {
        let r = self
            .routines
            .iter_mut()
            .find(|r| r.name.eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| format!("there's no routine called {name}"))?;
        r.enabled = enabled;
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Step, Trigger};

    fn sample(name: &str) -> Routine {
        Routine {
            name: name.into(),
            enabled: true,
            once: false,
            trigger: Trigger::Startup {},
            steps: vec![Step::Say {
                text: "hello".into(),
            }],
            approved: vec![],
            created: String::new(),
        }
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kayra-routines-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("routines.toml")
    }

    #[test]
    fn save_reload_and_backup() {
        let path = temp("save");
        let mut store = RoutineStore::open(&path);
        assert!(store.list().is_empty());
        assert!(!store.upsert(sample("Hello")).unwrap());
        assert!(store.upsert(sample("hello")).unwrap(), "same name replaces");
        store.upsert(sample("Other")).unwrap();
        assert!(path.with_extension("toml.bak").exists());

        let again = RoutineStore::open(&path);
        assert_eq!(again.list().len(), 2);
        assert!(again.find("OTHER").is_some());

        store.set_enabled("other", false).unwrap();
        store.remove("hello").unwrap();
        assert!(store.remove("nope").is_err());
        let again = RoutineStore::open(&path);
        assert_eq!(again.list().len(), 1);
        assert!(!again.list()[0].enabled);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_broken_file_is_never_overwritten() {
        let path = temp("broken");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[[routine]]\nname = ").unwrap();
        let mut store = RoutineStore::open(&path);
        assert!(store.error().is_some());
        assert!(store.list().is_empty());
        assert!(store.upsert(sample("x")).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[[routine]]\nname = "
        );

        // Fixing it by hand is picked up.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(
            &path,
            "[[routine]]\nname = \"Hi\"\ntrigger = { kind = \"startup\" }\nsteps = [{ kind = \"say\", text = \"hi\" }]\n",
        )
        .unwrap();
        store.reload_if_changed();
        assert!(store.error().is_none());
        assert_eq!(store.list().len(), 1);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
