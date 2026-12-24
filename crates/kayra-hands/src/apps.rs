//! App names: catalogue lookup and fuzzy matching for everything else.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use serde::Deserialize;

/// One app from the catalogue (`crates/kayra-core/data/catalog.toml`, plus the user's own
/// `%APPDATA%\Kayra\catalog.toml`). Data, not code: add apps there, not here.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct AppEntry {
    /// Spoken names, lowercase.
    pub names: Vec<String>,
    /// Name used in spoken replies.
    pub display: String,
    /// What to hand to ShellExecute: an exe on PATH/App Paths, or a URI like ms-settings:.
    pub launch: String,
    /// Process image names (lowercase) whose windows belong to this app, for closing.
    #[serde(default)]
    pub processes: Vec<String>,
    /// Window-title text for Store apps hosted by ApplicationFrameHost.
    #[serde(default)]
    pub title: Option<String>,
}

/// The catalogue entry for a spoken name, if there is one.
pub fn resolve_alias<'a>(name: &str, catalogue: &'a [AppEntry]) -> Option<&'a AppEntry> {
    let name = name.trim().to_lowercase();
    catalogue
        .iter()
        .find(|a| a.names.contains(&name))
}

/// The best fuzzy match for `query` among `candidates`, with its index. Exact, prefix and
/// whole-word matches beat scattered letter matches; weak matches return None, because
/// opening the wrong program is worse than asking.
pub fn best_match(query: &str, candidates: &[String]) -> Option<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    if let Some(i) = candidates.iter().position(|c| c.to_lowercase() == q) {
        return Some(i);
    }
    // Shortest candidate that starts with the query, then whole-word containment.
    let starts = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.to_lowercase().starts_with(&q))
        .min_by_key(|(_, c)| c.len());
    if let Some((i, _)) = starts {
        return Some(i);
    }
    let word = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.to_lowercase()
                .split(|ch: char| !ch.is_alphanumeric())
                .any(|w| w == q)
        })
        .min_by_key(|(_, c)| c.len());
    if let Some((i, _)) = word {
        return Some(i);
    }
    let mut matcher = Matcher::new(Config::DEFAULT);
    let pattern = Pattern::parse(&q, CaseMatching::Ignore, Normalization::Smart);
    let mut buf = Vec::new();
    let threshold = (q.chars().count() as u32) * 16 + 8;
    candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            pattern
                .score(Utf32Str::new(c, &mut buf), &mut matcher)
                .map(|s| (i, s))
        })
        .filter(|(_, s)| *s >= threshold)
        .max_by_key(|(_, s)| *s)
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn aliases() {
        let catalogue = vec![AppEntry {
            names: vec!["calculator".into(), "calc".into()],
            display: "Calculator".into(),
            launch: "calc.exe".into(),
            processes: vec![],
            title: Some("Calculator".into()),
        }];
        assert_eq!(
            resolve_alias("Calc", &catalogue).unwrap().launch,
            "calc.exe"
        );
        assert!(resolve_alias("something else", &catalogue).is_none());
    }

    #[test]
    fn matching_prefers_exact_then_prefix() {
        let c = names(&[
            "Visual Studio Code",
            "Visual Studio Installer",
            "Zoom",
            "Zoom Outlook Plugin",
        ]);
        assert_eq!(best_match("zoom", &c), Some(2));
        assert_eq!(best_match("visual studio", &c), Some(0));
        assert_eq!(best_match("studio", &c), Some(0));
    }

    #[test]
    fn weak_matches_are_refused() {
        let c = names(&["Audacity", "Blender"]);
        assert_eq!(best_match("xq", &c), None);
    }

    #[test]
    fn fuzzy_finds_close_spelling() {
        let c = names(&["OBS Studio", "Blender", "Spotify"]);
        assert_eq!(best_match("obs studio", &c), Some(0));
        assert_eq!(best_match("blendr", &c), Some(1));
    }
}
