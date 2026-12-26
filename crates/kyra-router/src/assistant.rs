//! Kyra's own data: memory ("remember that...", "what do you remember about me", "forget
//! ...") and backups ("back up my Kyra data", "restore my last backup"). These are the
//! user's explicit words, so they're answered without the brain. The brain can do the same
//! through its `remember`, `forget`, `backup_data` and `restore_backup` tools.

use crate::commands::Command;
use kyra_policy::Action;

fn act(domain: &str, verb: &str) -> Option<Command> {
    Some(Command::Action(Action::new(domain, verb)))
}

pub(crate) fn match_assistant(t: &str) -> Option<Command> {
    // ── Memory ──
    if matches!(
        t,
        "what do you remember"
            | "what do you remember about me"
            | "what do you know about me"
            | "what have you remembered"
            | "list what you remember"
            | "show my memory"
    ) {
        return act("memory", "list");
    }
    if matches!(
        t,
        "forget everything"
            | "forget everything you know"
            | "forget everything about me"
            | "forget everything you remember"
            | "clear your memory"
            | "erase your memory"
    ) {
        return act("memory", "forget_all");
    }
    for prefix in ["remember that", "please remember that", "remember"] {
        if let Some(rest) = t.strip_prefix(&format!("{prefix} ")) {
            let rest = rest.trim();
            // "remember to call mum at 5" is a reminder, not a fact: the brain makes it a
            // routine. "remember this" has nothing to keep.
            if rest.starts_with("to ") || matches!(rest, "this" | "that" | "it") || rest.is_empty()
            {
                return None;
            }
            return Some(Command::Action(
                Action::new("memory", "remember").param("text", rest),
            ));
        }
    }
    for prefix in ["forget that", "forget about", "forget"] {
        if let Some(rest) = t.strip_prefix(&format!("{prefix} ")) {
            let rest = rest.trim();
            if rest.is_empty() || matches!(rest, "it" | "this" | "that") {
                return None;
            }
            return Some(Command::Action(
                Action::new("memory", "forget").param("words", rest),
            ));
        }
    }

    // ── Research reports ──
    for (prefix, depth) in [
        ("run deep research on", "deep"),
        ("do deep research on", "deep"),
        ("deep research on", "deep"),
        ("deep research", "deep"),
        ("do research on", "quick"),
        ("research about", "quick"),
        ("research on", "quick"),
        ("research", "quick"),
    ] {
        if let Some(topic) = t.strip_prefix(&format!("{prefix} ")) {
            let topic = topic.trim();
            if topic.len() < 3 {
                return None;
            }
            return Some(Command::Action(
                Action::new("research", "start")
                    .target(topic)
                    .param("depth", depth),
            ));
        }
    }

    // ── Connecting Chrome (Open Browser Use) ──
    if matches!(
        t,
        "browser set up"
            | "browser setup"
            | "set up the browser"
            | "set up chrome"
            | "set up open browser use"
            | "set up the browser extension"
            | "set up the chrome extension"
            | "install the browser extension"
            | "install the chrome extension"
            | "connect chrome"
    ) {
        return act("kyra", "browser_setup");
    }

    // ── Updates ──
    if matches!(
        t,
        "check for updates"
            | "check for an update"
            | "update kyra"
            | "update yourself"
            | "is there a new version"
            | "is there a new version of kyra"
            | "are there any updates"
    ) {
        return act("kyra", "update_check");
    }

    // ── Starting with Windows ──
    if matches!(
        t,
        "start with windows"
            | "start kyra with windows"
            | "start when i sign in"
            | "start kyra when i sign in"
            | "open kyra when i sign in"
            | "run at startup"
            | "start at startup"
    ) {
        return act("kyra", "startup_on");
    }
    if matches!(
        t,
        "dont start with windows"
            | "do not start with windows"
            | "stop starting with windows"
            | "dont start kyra with windows"
            | "dont start when i sign in"
            | "dont run at startup"
    ) {
        return act("kyra", "startup_off");
    }
    if matches!(
        t,
        "do you start with windows" | "does kyra start with windows" | "do you run at startup"
    ) {
        return act("kyra", "startup_status");
    }

    // ── Saved page recipes ──
    if matches!(
        t,
        "list my recipes" | "what recipes do i have" | "show my recipes"
    ) {
        return act("recipe", "list");
    }
    for (prefix, suffix, verb) in [
        ("run the ", " recipe", "run"),
        ("run my ", " recipe", "run"),
        ("do the ", " recipe", "run"),
        ("run recipe ", "", "run"),
        ("delete the ", " recipe", "delete"),
        ("delete recipe ", "", "delete"),
    ] {
        if let Some(rest) = t.strip_prefix(prefix)
            && let Some(name) = rest.strip_suffix(suffix)
            && !name.trim().is_empty()
        {
            return Some(Command::Action(
                Action::new("recipe", verb).target(name.trim()),
            ));
        }
    }

    // ── Notifications inbox ──
    if matches!(
        t,
        "what did i miss"
            | "did i miss anything"
            | "any new notifications"
            | "read my notifications"
            | "read my new notifications"
            | "check my notifications"
            | "any notifications"
            | "who messaged me"
            | "any new messages"
            | "did anyone message me"
    ) {
        return Some(Command::Action(
            Action::new("inbox", "read").param("only_new", "true"),
        ));
    }
    if matches!(
        t,
        "read all my notifications" | "read all notifications" | "show all my notifications"
    ) {
        return Some(Command::Action(
            Action::new("inbox", "read").param("only_new", "false"),
        ));
    }

    // ── Proactive suggestions ──
    if matches!(
        t,
        "stop suggestions"
            | "stop proactive suggestions"
            | "stop making suggestions"
            | "turn off suggestions"
            | "no more suggestions"
            | "dont interrupt me"
            | "do not interrupt me"
            | "stop interrupting me"
    ) {
        return act("proactive", "off");
    }
    if matches!(
        t,
        "turn on suggestions"
            | "start suggestions"
            | "enable proactive mode"
            | "enable suggestions"
            | "you can interrupt me again"
            | "you can make suggestions"
    ) {
        return act("proactive", "on");
    }

    // ── Backups ──
    if matches!(
        t,
        "back up my kyra data"
            | "backup my kyra data"
            | "back up my data"
            | "backup my data"
            | "make a backup"
            | "back up kyra"
            | "backup kyra"
            | "create a backup"
    ) {
        return act("backup", "create");
    }
    if matches!(
        t,
        "restore my last backup"
            | "restore the last backup"
            | "restore my latest backup"
            | "restore the latest backup"
            | "restore my backup"
            | "restore from backup"
    ) {
        return Some(Command::Action(
            Action::new("backup", "restore").target("latest"),
        ));
    }
    if matches!(
        t,
        "list my backups" | "what backups do i have" | "show my backups"
    ) {
        return act("backup", "list");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(t: &str) -> Action {
        match match_assistant(t) {
            Some(Command::Action(a)) => a,
            other => panic!("{t:?} -> {other:?}"),
        }
    }

    #[test]
    fn memory_phrases() {
        let a = action("remember that my sisters name is asha");
        assert_eq!(
            (a.key().as_str(), a.get("text")),
            ("memory.remember", Some("my sisters name is asha"))
        );
        assert_eq!(
            action("remember i like tea").get("text"),
            Some("i like tea")
        );
        assert_eq!(match_assistant("remember to call mum at 5"), None);
        assert_eq!(match_assistant("remember this"), None);
        assert_eq!(action("what do you remember about me").key(), "memory.list");
        assert_eq!(
            action("forget that i like tea").get("words"),
            Some("i like tea")
        );
        assert_eq!(action("forget everything").key(), "memory.forget_all");
        assert_eq!(match_assistant("forget it"), None);
    }

    #[test]
    fn research_phrases() {
        let a = action("run deep research on solid state batteries");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref(), a.get("depth")),
            (
                "research.start",
                Some("solid state batteries"),
                Some("deep")
            )
        );
        assert_eq!(
            action("research the best budget laptops").get("depth"),
            Some("quick")
        );
        assert_eq!(match_assistant("research"), None);
    }

    #[test]
    fn startup_phrases() {
        assert_eq!(
            action("set up the browser extension").key(),
            "kyra.browser_setup"
        );
        assert_eq!(action("check for updates").key(), "kyra.update_check");
        assert_eq!(action("start with windows").key(), "kyra.startup_on");
        assert_eq!(action("dont start with windows").key(), "kyra.startup_off");
        assert_eq!(
            action("do you start with windows").key(),
            "kyra.startup_status"
        );
    }

    #[test]
    fn recipe_phrases() {
        assert_eq!(action("list my recipes").key(), "recipe.list");
        let a = action("run the timesheet recipe");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref()),
            ("recipe.run", Some("timesheet"))
        );
        let a = action("delete recipe timesheet");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref()),
            ("recipe.delete", Some("timesheet"))
        );
    }

    #[test]
    fn inbox_and_suggestion_phrases() {
        let a = action("what did i miss");
        assert_eq!(
            (a.key().as_str(), a.get("only_new")),
            ("inbox.read", Some("true"))
        );
        assert_eq!(
            action("read all my notifications").get("only_new"),
            Some("false")
        );
        assert_eq!(action("dont interrupt me").key(), "proactive.off");
        assert_eq!(action("turn on suggestions").key(), "proactive.on");
    }

    #[test]
    fn backup_phrases() {
        assert_eq!(action("back up my kyra data").key(), "backup.create");
        let a = action("restore my last backup");
        assert_eq!(
            (a.key().as_str(), a.target.as_deref()),
            ("backup.restore", Some("latest"))
        );
        assert_eq!(action("list my backups").key(), "backup.list");
    }
}
