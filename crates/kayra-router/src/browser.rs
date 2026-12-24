//! Chrome tab commands that are safe and common enough to answer without the brain:
//! switch to, close, mute and pin a tab by name or position, list tabs, reopen a closed tab,
//! close the others, and the bridge's own status and update. Everything else about the
//! browser ("summarize this page", "reply to Ana saying...") goes to the brain, which has the
//! `browser_*` tools. The actions run through the Chrome bridge (kayra-bridge).

use crate::commands::Command;
use crate::normalize::parse_number;
use kayra_policy::Action;

/// Which tab a phrase names.
#[derive(Debug, Clone, PartialEq)]
enum TabRef {
    Current,
    /// 1-based in the user's window; -1 is the last tab.
    Position(i64),
    Name(String),
    /// "all youtube tabs"
    All(String),
}

fn ordinal(word: &str) -> Option<i64> {
    Some(match word {
        "first" | "1st" => 1,
        "second" | "2nd" => 2,
        "third" | "3rd" => 3,
        "fourth" | "4th" => 4,
        "fifth" | "5th" => 5,
        "sixth" | "6th" => 6,
        "seventh" | "7th" => 7,
        "eighth" | "8th" => 8,
        "ninth" | "9th" => 9,
        "tenth" | "10th" => 10,
        "last" => -1,
        _ => return None,
    })
}

fn strip_owner(text: &str) -> &str {
    let mut t = text.trim();
    for prefix in ["the ", "my ", "our ", "a ", "an "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            t = rest.trim();
        }
    }
    t
}

fn tab_ref(phrase: &str) -> Option<TabRef> {
    let p = phrase.trim();
    if matches!(
        p,
        "tab"
            | "this tab"
            | "the tab"
            | "current tab"
            | "the current tab"
            | "this browser tab"
            | "the browser tab"
    ) {
        return Some(TabRef::Current);
    }
    if let Some(middle) = p.strip_prefix("all ").and_then(|r| r.strip_suffix(" tabs")) {
        let name = strip_owner(middle);
        if name.is_empty() || name == "other" || name == "the other" {
            return None;
        }
        return Some(TabRef::All(name.to_owned()));
    }
    if let Some(rest) = p.strip_prefix("tab ") {
        let rest = rest.strip_prefix("number ").unwrap_or(rest);
        let ws: Vec<&str> = rest.split(' ').collect();
        return match parse_number(&ws) {
            Some((n, used)) if used == ws.len() && n >= 1 => Some(TabRef::Position(n.into())),
            _ => None,
        };
    }
    let head = strip_owner(p.strip_suffix(" tab")?);
    if head.is_empty() {
        return Some(TabRef::Current);
    }
    if let Some(n) = ordinal(head) {
        return Some(TabRef::Position(n));
    }
    if matches!(
        head,
        "next" | "previous" | "other" | "new" | "this" | "current" | "that" | "same" | "browser"
    ) {
        return None;
    }
    Some(TabRef::Name(head.to_owned()))
}

fn browser(verb: &str) -> Action {
    Action::new("browser", verb)
}

/// The rest of the sentence after one of `prefixes`.
fn after<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find_map(|p| text.strip_prefix(&format!("{p} ")).map(str::trim))
}

fn switch_to(r: TabRef) -> Option<Command> {
    let a = match r {
        TabRef::Position(n) => browser("tab_switch").param("position", n.to_string()),
        TabRef::Name(name) => browser("tab_switch").target(name),
        TabRef::Current | TabRef::All(_) => return None,
    };
    Some(Command::Action(a))
}

/// A tab command, or `None` to let the rest of the router (or the brain) have it.
pub(crate) fn match_browser(t: &str) -> Option<Command> {
    // Google Meet screen sharing (asks first; Chrome's picker is where you choose what).
    let meet = |op: &str| Some(Command::Action(browser("meet_action").param("op", op)));
    if matches!(
        t,
        "share my screen"
            | "share my screen in meet"
            | "present my screen"
            | "start sharing my screen"
    ) {
        return Some(Command::Action(
            browser("meet_action")
                .param("op", "share")
                .param("surface", "screen"),
        ));
    }
    if matches!(
        t,
        "share a window" | "share a window in meet" | "share my window"
    ) {
        return Some(Command::Action(
            browser("meet_action")
                .param("op", "share")
                .param("surface", "window"),
        ));
    }
    if matches!(
        t,
        "stop sharing" | "stop sharing my screen" | "stop presenting" | "stop screen sharing"
    ) {
        return meet("stop_share");
    }
    if matches!(
        t,
        "am i sharing" | "am i sharing my screen" | "am i presenting"
    ) {
        return meet("sharing");
    }
    if matches!(
        t,
        "browser status"
            | "chrome status"
            | "is chrome connected"
            | "is the browser connected"
            | "is the extension connected"
            | "check the browser connection"
    ) {
        return Some(Command::Action(browser("status")));
    }
    if matches!(
        t,
        "browser update"
            | "update the browser extension"
            | "update the extension"
            | "reload the extension"
            | "update the chrome extension"
            | "reload the browser extension"
    ) {
        return Some(Command::Action(browser("extension_update")));
    }
    if matches!(
        t,
        "list my tabs"
            | "list tabs"
            | "list the tabs"
            | "list all tabs"
            | "list all my tabs"
            | "show my tabs"
            | "what tabs are open"
            | "what tabs do i have open"
            | "which tabs are open"
            | "what tabs do i have"
            | "how many tabs are open"
            | "how many tabs do i have open"
    ) {
        return Some(Command::Action(browser("tabs_list")));
    }
    if matches!(
        t,
        "close all other tabs"
            | "close other tabs"
            | "close the other tabs"
            | "close every other tab"
            | "close all tabs except this one"
            | "close all the other tabs"
            | "close all tabs but this one"
    ) {
        return Some(Command::Action(browser("tabs_close_others")));
    }
    if matches!(
        t,
        "reopen the tab i closed"
            | "reopen closed tab"
            | "reopen the closed tab"
            | "reopen the last tab"
            | "reopen last closed tab"
            | "reopen the last closed tab"
            | "bring back the tab i closed"
            | "bring back that tab"
            | "undo close tab"
    ) {
        return Some(Command::Action(browser("tab_reopen")));
    }
    if matches!(
        t,
        "reload this page"
            | "reload the page"
            | "refresh the page"
            | "refresh this page"
            | "reload this tab"
            | "refresh this tab"
            | "reload the tab"
            | "refresh the tab"
    ) {
        return Some(Command::Action(browser("tab_reload")));
    }

    // From here on, only sentences about a tab.
    let padded = format!(" {t} ");
    if !padded.contains(" tab ") && !padded.contains(" tabs ") {
        return None;
    }

    if let Some(rest) = after(t, &["close", "shut"]) {
        let a = match tab_ref(rest)? {
            TabRef::Current => browser("tab_close"),
            TabRef::Position(n) => browser("tab_close").param("position", n.to_string()),
            TabRef::Name(name) => browser("tab_close").target(name),
            TabRef::All(name) => browser("tab_close").target(name).param("all", "true"),
        };
        return Some(Command::Action(a));
    }
    for (verb, prefixes) in [
        ("tab_unmute", &["unmute"][..]),
        ("tab_mute", &["mute", "silence"][..]),
        ("tab_pin", &["pin", "unpin"][..]),
    ] {
        if let Some(rest) = after(t, prefixes) {
            let a = match tab_ref(rest)? {
                TabRef::Current => browser(verb),
                TabRef::Name(name) => browser(verb).param("tab", name),
                TabRef::Position(_) | TabRef::All(_) => return None,
            };
            return Some(Command::Action(a));
        }
    }
    if let Some(rest) = after(
        t,
        &[
            "switch to",
            "go to",
            "go back to",
            "jump to",
            "open",
            "show me",
            "show",
            "take me to",
            "bring up",
            "move to",
        ],
    ) {
        return switch_to(tab_ref(rest)?);
    }
    // "the third tab", "the last tab", "the youtube tab" on their own.
    if t.starts_with("the ") || t.starts_with("my ") {
        return switch_to(tab_ref(t)?);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meet_sharing() {
        let Some(Command::Action(a)) = match_browser("share my screen") else {
            panic!()
        };
        assert_eq!(
            (a.key().as_str(), a.get("op"), a.get("surface")),
            ("browser.meet_action", Some("share"), Some("screen"))
        );
        let Some(Command::Action(a)) = match_browser("stop sharing") else {
            panic!()
        };
        assert_eq!(a.get("op"), Some("stop_share"));
    }

    fn action(text: &str) -> Action {
        match match_browser(text) {
            Some(Command::Action(a)) => a,
            other => panic!("{text:?} -> {other:?}"),
        }
    }

    #[test]
    fn switching() {
        let a = action("switch to the youtube tab");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref()),
            ("browser.tab_switch", Some("youtube"))
        );
        assert_eq!(
            action("go to my gmail tab").target.as_deref(),
            Some("gmail")
        );
        assert_eq!(
            action("open the google sheets tab").target.as_deref(),
            Some("google sheets")
        );
        assert_eq!(action("go to the third tab").get("position"), Some("3"));
        assert_eq!(action("switch to tab 4").get("position"), Some("4"));
        assert_eq!(
            action("switch to tab number two").get("position"),
            Some("2")
        );
        assert_eq!(action("the last tab").get("position"), Some("-1"));
        assert_eq!(action("the youtube tab").target.as_deref(), Some("youtube"));
    }

    #[test]
    fn closing() {
        let a = action("close the youtube tab");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref()),
            ("browser.tab_close", Some("youtube"))
        );
        assert!(a.get("all").is_none());
        let a = action("close all youtube tabs");
        assert_eq!(
            (a.target.as_deref(), a.get("all")),
            (Some("youtube"), Some("true"))
        );
        assert_eq!(
            action("close all the reddit tabs").target.as_deref(),
            Some("reddit")
        );
        let a = action("close this tab");
        assert!(a.target.is_none() && a.params.is_empty());
        assert_eq!(action("close the second tab").get("position"), Some("2"));
        assert_eq!(action("close the last tab").get("position"), Some("-1"));
        assert_eq!(
            action("close all other tabs").key(),
            "browser.tabs_close_others"
        );
    }

    #[test]
    fn other_tab_commands() {
        assert_eq!(action("list my tabs").key(), "browser.tabs_list");
        assert_eq!(action("mute this tab").key(), "browser.tab_mute");
        let a = action("mute the youtube tab");
        assert_eq!(a.get("tab"), Some("youtube"));
        assert_eq!(action("unmute this tab").key(), "browser.tab_unmute");
        assert_eq!(action("pin this tab").key(), "browser.tab_pin");
        assert_eq!(
            action("reopen the tab i closed").key(),
            "browser.tab_reopen"
        );
        assert_eq!(action("refresh the page").key(), "browser.tab_reload");
        assert_eq!(action("browser status").key(), "browser.status");
        assert_eq!(
            action("update the browser extension").key(),
            "browser.extension_update"
        );
    }

    #[test]
    fn leaves_the_rest_alone() {
        for text in [
            "open youtube",
            "close notepad",
            "mute",
            "switch to the next tab",
            "close all tabs",
            "open a new tab",
            "summarize this tab",
            "what's on this page",
            "close the window",
        ] {
            assert_eq!(match_browser(text), None, "{text}");
        }
    }
}
