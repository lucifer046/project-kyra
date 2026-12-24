use crate::action::Action;
use std::time::{Duration, Instant};

/// Holds at most one pending high-risk action, bound to its fingerprint, expiring after a TTL.
/// A "yes" resolves exactly the stored action, and a forgotten prompt cannot be answered by an
/// unrelated "sure" later on.
#[derive(Debug)]
pub struct Confirmations {
    ttl: Duration,
    pending: Option<Pending>,
}

#[derive(Debug, Clone)]
struct Pending {
    action: Action,
    fingerprint: String,
    expires: Instant,
    prompt: String,
}

impl Default for Confirmations {
    fn default() -> Self {
        Self::new(Duration::from_secs(60))
    }
}

impl Confirmations {
    pub fn new(ttl: Duration) -> Self {
        Self { ttl, pending: None }
    }

    /// Stores `action` as pending, replacing any previous one, and returns the question.
    pub fn request(&mut self, action: Action, prompt: impl Into<String>) -> String {
        self.request_at(action, prompt, Instant::now())
    }

    pub fn request_at(
        &mut self,
        action: Action,
        prompt: impl Into<String>,
        now: Instant,
    ) -> String {
        let prompt = prompt.into();
        self.pending = Some(Pending {
            fingerprint: action.fingerprint(),
            action,
            expires: now + self.ttl,
            prompt: prompt.clone(),
        });
        prompt
    }

    /// The pending action if one is live. Expiry is evaluated here.
    pub fn peek(&mut self) -> Option<&Action> {
        self.peek_at(Instant::now())
    }

    pub fn peek_at(&mut self, now: Instant) -> Option<&Action> {
        if self.pending.as_ref().is_some_and(|p| now >= p.expires) {
            self.pending = None;
        }
        self.pending.as_ref().map(|p| &p.action)
    }

    /// Takes the pending action, clearing it. Checks the fingerprint still matches.
    pub fn consume(&mut self) -> Option<Action> {
        self.consume_at(Instant::now())
    }

    pub fn consume_at(&mut self, now: Instant) -> Option<Action> {
        self.peek_at(now)?;
        let pending = self.pending.take()?;
        (pending.action.fingerprint() == pending.fingerprint).then_some(pending.action)
    }

    pub fn cancel(&mut self) -> bool {
        self.pending.take().is_some()
    }

    pub fn prompt(&self) -> Option<&str> {
        self.pending.as_ref().map(|p| p.prompt.as_str())
    }
}

/// An answer to a pending confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmReply {
    Yes,
    No,
}

const AFFIRMATIVE: &[&str] = &[
    "yes",
    "yeah",
    "yep",
    "yup",
    "sure",
    "ok",
    "okay",
    "do it",
    "go ahead",
    "proceed",
    "confirm",
    "confirmed",
    "affirmative",
    "please do",
    "yes please",
    "yes do it",
    "haan",
    "ha",
    "हाँ",
    "हां",
];
const NEGATIVE: &[&str] = &[
    "no",
    "nope",
    "nah",
    "cancel",
    "stop that",
    "dont",
    "do not",
    "never mind",
    "nevermind",
    "forget it",
    "abort",
    "negative",
    "no thanks",
    "nahi",
    "नहीं",
];

/// Exact match on the cleaned utterance, never a substring test: "yes, and also open chrome"
/// is a new instruction. Returns None when the text is not an answer.
pub fn read_confirmation_reply(text: &str) -> Option<ConfirmReply> {
    let cleaned: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '.' | ',' | '!' | '?' | '\''))
        .collect();
    let cleaned = cleaned
        .split_whitespace()
        .filter(|w| !matches!(*w, "kayra" | "please" | "just"))
        .collect::<Vec<_>>()
        .join(" ");
    if AFFIRMATIVE.contains(&cleaned.as_str()) || cleaned == "yes please" {
        Some(ConfirmReply::Yes)
    } else if NEGATIVE.contains(&cleaned.as_str()) {
        Some(ConfirmReply::No)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yes_resolves_exactly_the_pending_action() {
        let mut c = Confirmations::default();
        let shutdown = Action::new("system", "shutdown").param("power_target", "computer");
        c.request(shutdown.clone(), "Shut down the computer?");
        assert_eq!(c.consume(), Some(shutdown));
        assert_eq!(c.consume(), None, "a confirmation authorises one action");
    }

    #[test]
    fn pending_expires() {
        let mut c = Confirmations::new(Duration::from_secs(60));
        let now = Instant::now();
        c.request_at(Action::new("file", "delete").target("x"), "Delete x?", now);
        assert!(c.peek_at(now + Duration::from_secs(30)).is_some());
        assert!(c.consume_at(now + Duration::from_secs(61)).is_none());
    }

    #[test]
    fn replies_are_exact() {
        assert_eq!(read_confirmation_reply("Yes."), Some(ConfirmReply::Yes));
        assert_eq!(read_confirmation_reply("no"), Some(ConfirmReply::No));
        assert_eq!(read_confirmation_reply("Don't"), Some(ConfirmReply::No));
        assert_eq!(read_confirmation_reply("yes and open chrome"), None);
        assert_eq!(read_confirmation_reply("no thanks close the tab"), None);
    }
}
