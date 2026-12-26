//! Chrome tab commands that are safe and common enough to answer without the brain: switch to
//! and close a tab by name, list tabs, reload, and the connection's status. Everything else
//! about the browser ("summarize this page", "reply to Ana saying...") goes to the brain, which
//! has the `browser_*` tools. The actions run through Open Browser Use (kyra-browser).

use crate::commands::Command;
use kyra_policy::Action;

/// Which tab a phrase names.
#[derive(Debug, Clone, PartialEq)]
enum TabRef {
    Current,
    Name(String),
    /// "all youtube tabs"
    All(String),
}

/// "the third tab", "the last tab": Open Browser Use doesn't know the order of tabs, so the
/// brain gets these (it can press Ctrl and a number).
fn is_ordinal(word: &str) -> bool {
    matches!(
        word,
        "first"
            | "second"
            | "third"
            | "fourth"
            | "fifth"
            | "sixth"
            | "seventh"
            | "eighth"
            | "ninth"
            | "tenth"
            | "last"
    ) || ["st", "nd", "rd", "th"].iter().any(|end| {
        word.strip_suffix(end)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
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
    let head = strip_owner(p.strip_suffix(" tab")?);
    if head.is_empty() {
        return Some(TabRef::Current);
    }
    if is_ordinal(head) {
        return None;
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
            | "is open browser use connected"
            | "check the browser connection"
    ) {
        return Some(Command::Action(browser("status")));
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
            TabRef::Name(name) => browser("tab_close").target(name),
            TabRef::All(name) => browser("tab_close").target(name).param("all", "true"),
        };
        return Some(Command::Action(a));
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
    // "the youtube tab" on its own.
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
    }

    #[test]
    fn other_tab_commands() {
        assert_eq!(action("list my tabs").key(), "browser.tabs_list");
        assert_eq!(action("refresh the page").key(), "browser.tab_reload");
        assert_eq!(action("browser status").key(), "browser.status");
    }

    #[test]
    fn leaves_the_rest_alone() {
        for text in [
            "open youtube",
            "close notepad",
            "mute",
            "switch to the next tab",
            "close all tabs",
            // Open Browser Use can't do these; the brain may find another way.
            "close all other tabs",
            "close the second tab",
            "go to the 3rd tab",
            "switch to tab 4",
            "the last tab",
            "mute this tab",
            "pin this tab",
            "reopen the tab i closed",
            "open a new tab",
            "summarize this tab",
            "what's on this page",
            "close the window",
        ] {
            assert_eq!(match_browser(text), None, "{text}");
        }
    }
}
