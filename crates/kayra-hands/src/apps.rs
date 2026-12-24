//! App names: a table of common Windows apps and fuzzy matching for everything else.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// A spoken app name and how to start and recognise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppAlias {
    /// Display name used in spoken replies.
    pub display: &'static str,
    /// What to hand to ShellExecute: an exe on PATH/App Paths, or a URI like ms-settings:.
    pub launch: &'static str,
    /// Process image names (lowercase) whose windows belong to this app, for closing.
    pub processes: &'static [&'static str],
    /// Window-title words for apps hosted by ApplicationFrameHost (Store apps).
    pub title: Option<&'static str>,
}

const fn app(
    display: &'static str,
    launch: &'static str,
    processes: &'static [&'static str],
    title: Option<&'static str>,
) -> AppAlias {
    AppAlias {
        display,
        launch,
        processes,
        title,
    }
}

const ALIASES: &[(&[&str], AppAlias)] = &[
    (
        &["notepad"],
        app("Notepad", "notepad.exe", &["notepad.exe"], None),
    ),
    (
        &["calculator", "calc"],
        app(
            "Calculator",
            "calc.exe",
            &["calculatorapp.exe", "calculator.exe"],
            Some("Calculator"),
        ),
    ),
    (
        &["paint", "ms paint", "mspaint"],
        app("Paint", "mspaint.exe", &["mspaint.exe"], None),
    ),
    (
        &["file explorer", "explorer", "files", "my files", "this pc"],
        app("File Explorer", "explorer.exe", &[], Some("File Explorer")),
    ),
    (
        &["task manager"],
        app("Task Manager", "taskmgr.exe", &["taskmgr.exe"], None),
    ),
    (
        &["settings", "windows settings", "pc settings"],
        app(
            "Settings",
            "ms-settings:",
            &["systemsettings.exe"],
            Some("Settings"),
        ),
    ),
    (
        &["control panel"],
        app("Control Panel", "control.exe", &[], Some("Control Panel")),
    ),
    (
        &["command prompt", "cmd"],
        app("Command Prompt", "cmd.exe", &["cmd.exe"], None),
    ),
    (
        &["terminal", "windows terminal"],
        app("Terminal", "wt.exe", &["windowsterminal.exe"], None),
    ),
    (
        &["powershell"],
        app("PowerShell", "powershell.exe", &["powershell.exe"], None),
    ),
    (
        &["chrome", "google chrome", "browser"],
        app("Chrome", "chrome.exe", &["chrome.exe"], None),
    ),
    (
        &["edge", "microsoft edge"],
        app("Edge", "msedge.exe", &["msedge.exe"], None),
    ),
    (
        &["firefox", "mozilla firefox"],
        app("Firefox", "firefox.exe", &["firefox.exe"], None),
    ),
    (
        &["vs code", "vscode", "visual studio code", "code"],
        app("VS Code", "code", &["code.exe"], None),
    ),
    (
        &["word", "microsoft word", "ms word"],
        app("Word", "winword.exe", &["winword.exe"], None),
    ),
    (
        &["excel", "microsoft excel", "ms excel"],
        app("Excel", "excel.exe", &["excel.exe"], None),
    ),
    (
        &["powerpoint", "microsoft powerpoint", "ppt"],
        app("PowerPoint", "powerpnt.exe", &["powerpnt.exe"], None),
    ),
    (
        &["outlook"],
        app("Outlook", "outlook.exe", &["outlook.exe", "olk.exe"], None),
    ),
    (
        &["spotify"],
        app("Spotify", "spotify:", &["spotify.exe"], None),
    ),
    (
        &["camera"],
        app("Camera", "microsoft.windows.camera:", &[], Some("Camera")),
    ),
    (
        &["microsoft store", "store"],
        app(
            "Microsoft Store",
            "ms-windows-store:",
            &[],
            Some("Microsoft Store"),
        ),
    ),
    (
        &["clock", "alarms", "alarm"],
        app("Clock", "ms-clock:", &[], Some("Clock")),
    ),
    (
        &["photos"],
        app("Photos", "ms-photos:", &["photos.exe"], Some("Photos")),
    ),
    (
        &["snipping tool"],
        app(
            "Snipping Tool",
            "ms-screenclip:",
            &["snippingtool.exe"],
            Some("Snipping Tool"),
        ),
    ),
    (
        &["discord"],
        app("Discord", "discord:", &["discord.exe"], None),
    ),
    (
        &["telegram"],
        app("Telegram", "tg:", &["telegram.exe"], None),
    ),
];

/// The built-in entry for a spoken name, if there is one.
pub fn resolve_alias(name: &str) -> Option<AppAlias> {
    let name = name.trim().to_lowercase();
    ALIASES
        .iter()
        .find(|(names, _)| names.contains(&name.as_str()))
        .map(|(_, a)| *a)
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
        assert_eq!(resolve_alias("Calculator").unwrap().launch, "calc.exe");
        assert_eq!(resolve_alias("vs code").unwrap().display, "VS Code");
        assert!(resolve_alias("something else").is_none());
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
