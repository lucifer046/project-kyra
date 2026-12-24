//! Memory: facts you ask Kayra to keep ("remember that my sister's name is Asha").
//!
//! Facts live in the `memory` table of `kayra.db` (at most 200, 300 characters each) and go
//! to the brain with every question, so Claude can use them without a tool call. Only your
//! own words add a fact: "remember that ..." by voice or typing, or the brain's `remember`
//! tool, whose description says to use it only when you ask. Kayra repeats what it kept, so a
//! fact you didn't ask for never goes unnoticed. "Forget everything" asks first.

use crate::Core;
use kayra_policy::{Action, ActionResult};

fn spoken_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{}; and {last}", init.join("; ")),
    }
}

/// "my sister's name is Asha" -> "your sister's name is Asha", for repeating a fact back.
pub(crate) fn as_you(text: &str) -> String {
    text.split(' ')
        .map(|w| match w.to_lowercase().as_str() {
            "i" => "you".to_owned(),
            "i'm" | "im" => "you're".to_owned(),
            "my" => "your".to_owned(),
            "me" => "you".to_owned(),
            "mine" => "yours".to_owned(),
            "am" => "are".to_owned(),
            _ => w.to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The router cleans text (lowercase, no punctuation). A fact is kept as you said or typed it:
/// "Remember that my sister's name is Asha." keeps "my sister's name is Asha".
/// The same for a research topic ("research Rust's async story" keeps the apostrophe).
pub(crate) fn keep_original_wording(action: Action, original: &str) -> Action {
    let keys: &[&str] = match action.key().as_str() {
        "memory.remember" => &["remember that ", "remember "],
        "research.start" => &["research on ", "research about ", "research "],
        _ => return action,
    };
    let lower = original.to_lowercase();
    let found = keys
        .iter()
        .find_map(|key| lower.find(key).map(|i| i + key.len()));
    let Some(rest) = found.and_then(|i| original.get(i..)) else {
        return action;
    };
    let rest = rest.trim().trim_end_matches(['.', '!', '?']).trim();
    if rest.is_empty() {
        return action;
    }
    if action.key() == "research.start" {
        Action {
            target: Some(rest.to_owned()),
            ..action
        }
    } else {
        action.param("text", rest)
    }
}

impl Core {
    /// The remembered facts, oldest first, for the brain and the dashboard.
    pub fn memories(&self) -> Vec<String> {
        self.store
            .lock()
            .expect("store")
            .memories()
            .map(|rows| rows.into_iter().map(|m| m.text).collect())
            .unwrap_or_default()
    }

    pub(crate) fn run_memory_action(&self, action: &Action) -> ActionResult {
        let store = self.store.lock().expect("store");
        match action.verb.as_str() {
            "remember" => {
                let text = action.get("text").unwrap_or("").trim();
                if text.is_empty() {
                    return ActionResult::failed("What should I remember?");
                }
                match store.remember(text) {
                    Ok(true) => {
                        ActionResult::ok(format!("Okay, I'll remember that {}.", as_you(text)))
                    }
                    Ok(false) => ActionResult::ok("I already remember that."),
                    Err(e) => ActionResult::failed(format!("I couldn't save that: {e}")),
                }
            }
            "list" => match store.memories() {
                Ok(rows) if rows.is_empty() => {
                    ActionResult::ok("You haven't asked me to remember anything yet.")
                }
                Ok(rows) => {
                    let facts: Vec<String> = rows.iter().map(|m| as_you(&m.text)).collect();
                    ActionResult::ok(format!("I remember that {}.", spoken_list(&facts)))
                }
                Err(e) => ActionResult::failed(format!("I couldn't read my memory: {e}")),
            },
            "forget" => {
                let words = action.get("words").unwrap_or("");
                match store.forget_matching(words) {
                    Ok(gone) if gone.is_empty() => ActionResult::not_found(format!(
                        "I don't remember anything about {}.",
                        as_you(words)
                    )),
                    Ok(gone) if gone.len() == 1 => {
                        ActionResult::ok(format!("Forgotten: {}.", as_you(&gone[0])))
                    }
                    Ok(gone) => ActionResult::ok(format!("Forgot {} things.", gone.len())),
                    Err(e) => ActionResult::failed(format!("I couldn't: {e}")),
                }
            }
            "forget_all" => match store.forget_all() {
                Ok(0) => ActionResult::ok("There was nothing to forget."),
                Ok(n) => ActionResult::ok(format!(
                    "Done. I've forgotten all {n} thing{} you asked me to remember.",
                    if n == 1 { "" } else { "s" }
                )),
                Err(e) => ActionResult::failed(format!("I couldn't: {e}")),
            },
            other => ActionResult::failed(format!("Kayra has no memory action called {other}.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_are_repeated_back_to_you() {
        assert_eq!(
            as_you("my sister's name is Asha"),
            "your sister's name is Asha"
        );
        assert_eq!(
            as_you("I am allergic to peanuts"),
            "you are allergic to peanuts"
        );
    }
}
