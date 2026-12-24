//! The notifications inbox: "what did I miss?" reads the notifications Windows is holding
//! (WhatsApp, Outlook, Teams, reminders) and says the new ones.
//!
//! Nothing is stored on disk. The core remembers, for this run of Kayra only, which
//! notifications it has already reported, so "anything new?" means new since you last asked.
//! Windows asks the user once before Kayra may read notifications; only a request from the
//! user can bring that prompt up (background checks for suggestions never do).

use crate::Core;
use kayra_hands::Notice;
use kayra_policy::{Action, ActionResult};
use std::collections::HashSet;

/// What the core remembers about notifications in this run.
#[derive(Debug, Default)]
pub(crate) struct Inbox {
    /// Reported to the user (by "what did I miss" or the brain's tool).
    reported: HashSet<(String, u32, i64)>,
    /// Counted in a spoken suggestion, so the same ones don't prompt twice.
    nudged: HashSet<(String, u32, i64)>,
}

/// The most notifications read out in one answer.
const SPOKEN_MAX: usize = 8;

fn key(n: &Notice) -> (String, u32, i64) {
    (n.app.clone(), n.id, n.at_unix)
}

/// Kayra's own notifications are not news to you.
fn from_others(list: Vec<Notice>) -> Vec<Notice> {
    list.into_iter()
        .filter(|n| !n.app.to_lowercase().contains("kayra"))
        .collect()
}

/// One notification as a line: "WhatsApp, Ana: Lunch today?".
fn line(n: &Notice) -> String {
    let mut s = if n.app.is_empty() {
        "An app".to_owned()
    } else {
        n.app.clone()
    };
    if !n.title.is_empty() {
        s.push_str(&format!(", {}", n.title));
    }
    if !n.body.is_empty() {
        let body: String = n.body.chars().take(160).collect();
        s.push_str(&format!(": {body}"));
    }
    s
}

/// "2 from WhatsApp and 1 from Outlook".
pub(crate) fn by_app(list: &[Notice]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for n in list {
        let app = if n.app.is_empty() { "an app" } else { &n.app };
        match counts.iter_mut().find(|(a, _)| a == app) {
            Some((_, c)) => *c += 1,
            None => counts.push((app.to_owned(), 1)),
        }
    }
    let parts: Vec<String> = counts
        .into_iter()
        .map(|(app, c)| format!("{c} from {app}"))
        .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

impl Core {
    /// `inbox.read`: the notifications, the new ones or all of them.
    pub(crate) async fn run_inbox_action(&self, action: &Action) -> ActionResult {
        let only_new = action.get("only_new") == Some("true");
        let hands = self.hands.clone();
        let list = match tokio::task::spawn_blocking(move || hands.notifications(true)).await {
            Ok(Ok(list)) => from_others(list),
            Ok(Err(e)) => return ActionResult::failed(e),
            Err(_) => return ActionResult::failed("Something went wrong reading notifications."),
        };
        let shown: Vec<Notice> = {
            let mut inbox = self.inbox.lock().expect("inbox");
            let shown = list
                .iter()
                .filter(|n| !only_new || !inbox.reported.contains(&key(n)))
                .cloned()
                .collect();
            for n in &list {
                inbox.reported.insert(key(n));
                inbox.nudged.insert(key(n));
            }
            shown
        };
        if shown.is_empty() {
            return ActionResult::ok(if only_new {
                "Nothing new."
            } else {
                "There are no notifications."
            });
        }
        let count = shown.len();
        let lines: Vec<String> = shown.iter().take(SPOKEN_MAX).map(line).collect();
        let more = count.saturating_sub(SPOKEN_MAX);
        let mut text = format!(
            "{count} {}notification{}: {}.\n{}",
            if only_new { "new " } else { "" },
            if count == 1 { "" } else { "s" },
            by_app(&shown),
            lines.join("\n")
        );
        if more > 0 {
            text.push_str(&format!("\nAnd {more} more."));
        }
        ActionResult::ok(text)
    }

    /// New notifications not yet reported or mentioned in a suggestion, without asking
    /// Windows for permission. `None` when they can't be read.
    pub(crate) fn unmentioned_notifications(&self) -> Option<Vec<Notice>> {
        let list = from_others(self.hands.notifications(false).ok()?);
        let inbox = self.inbox.lock().expect("inbox");
        Some(
            list.into_iter()
                .filter(|n| !inbox.reported.contains(&key(n)) && !inbox.nudged.contains(&key(n)))
                .collect(),
        )
    }

    /// These were counted in a spoken suggestion.
    pub(crate) fn mark_mentioned(&self, list: &[Notice]) {
        let mut inbox = self.inbox.lock().expect("inbox");
        for n in list {
            inbox.nudged.insert(key(n));
        }
    }
}
