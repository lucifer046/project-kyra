//! The catalogue of known apps and websites, loaded from data files instead of code.
//!
//! Built in: `crates/kayra-core/data/catalog.toml` (compiled into the binary).
//! Yours: `%APPDATA%\Kayra\catalog.toml`, same shape, checked first so it overrides.

use crate::Paths;
use kayra_hands::AppEntry;
use kayra_router::SiteEntry;
use serde::Deserialize;

const BUILT_IN: &str = include_str!("../data/catalog.toml");

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Catalogue {
    #[serde(default)]
    pub app: Vec<AppEntry>,
    #[serde(default)]
    pub site: Vec<SiteEntry>,
}

impl Catalogue {
    /// The built-in catalogue only.
    pub fn built_in() -> Self {
        toml::from_str(BUILT_IN).expect("the built-in catalogue is valid TOML (checked by a test)")
    }

    /// Your catalogue (if any) followed by the built-in one. A broken user file is reported
    /// and skipped, never fatal.
    pub fn load(paths: &Paths) -> (Self, Option<String>) {
        let mut merged = Self::default();
        let mut error = None;
        let user = paths.config_dir.join("catalog.toml");
        if let Ok(text) = std::fs::read_to_string(&user) {
            match toml::from_str::<Catalogue>(&text) {
                Ok(mine) => merged = mine,
                Err(e) => error = Some(format!("{}: {e}", user.display())),
            }
        }
        let built_in = Self::built_in();
        merged.app.extend(built_in.app);
        merged.site.extend(built_in.site);
        (merged, error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_parses_and_has_basics() {
        let c = Catalogue::built_in();
        assert!(
            c.app
                .iter()
                .any(|a| a.names.contains(&"notepad".to_owned()))
        );
        assert!(
            c.site
                .iter()
                .any(|s| s.names.contains(&"youtube".to_owned()))
        );
        for a in &c.app {
            assert!(!a.names.is_empty() && !a.launch.is_empty(), "{a:?}");
            assert!(
                a.names.iter().all(|n| n == &n.to_lowercase()),
                "names must be lowercase: {a:?}"
            );
        }
        for s in &c.site {
            assert!(s.url.starts_with("https://"), "{s:?}");
        }
    }

    #[test]
    fn user_entries_come_first() {
        let dir = std::env::temp_dir().join(format!("kayra-cat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("catalog.toml"),
            "[[site]]\nnames = [\"youtube\"]\nurl = \"https://m.youtube.com\"\n",
        )
        .unwrap();
        let paths = Paths {
            config_dir: dir.clone(),
            data_dir: dir.clone(),
        };
        let (c, err) = Catalogue::load(&paths);
        assert!(err.is_none());
        assert_eq!(c.site[0].url, "https://m.youtube.com");
        let _ = std::fs::remove_dir_all(dir);
    }
}
