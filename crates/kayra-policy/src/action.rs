use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// One structured intent. Policy, hands and the audit log all read named fields instead of
/// re-parsing the user's sentence.
///
/// `domain` is one of: app, window, browser, media, keyboard, mouse, clipboard, system, file,
/// shell, screen, timer, info. `verb` is the action within it ("open", "set_volume", ...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub domain: String,
    pub verb: String,
    /// What it acts on. `None` or "current" means the foreground window / active thing.
    pub target: Option<String>,
    pub params: BTreeMap<String, String>,
    /// 0..1. The router sets a lower value when it had to guess.
    pub confidence: f32,
}

impl Action {
    pub fn new(domain: &str, verb: &str) -> Self {
        Self {
            domain: domain.to_owned(),
            verb: verb.to_owned(),
            target: None,
            params: BTreeMap::new(),
            confidence: 1.0,
        }
    }

    pub fn target(mut self, target: impl Into<String>) -> Self {
        self.target = Some(target.into());
        self
    }

    pub fn param(mut self, key: &str, value: impl Into<String>) -> Self {
        self.params.insert(key.to_owned(), value.into());
        self
    }

    pub fn confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence;
        self
    }

    /// `domain.verb`, the identity used for policy lookups.
    pub fn key(&self) -> String {
        format!("{}.{}", self.domain, self.verb)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.params.get(key).map(String::as_str)
    }

    /// Stable identity of this exact action. A confirmation is bound to it, so a "yes" to
    /// "delete the build folder" can never run "delete Documents".
    pub fn fingerprint(&self) -> String {
        let params: Vec<String> = self
            .params
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        format!(
            "{}|{}|{}",
            self.key(),
            self.target.as_deref().unwrap_or(""),
            params.join(",")
        )
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.key())?;
        if let Some(t) = &self.target {
            write!(f, " {t:?}")?;
        }
        Ok(())
    }
}

/// Outcome of an execution attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Ok,
    Failed,
    /// Policy said DENY.
    Blocked,
    NeedsConfirmation,
    /// Several valid targets; Kayra must ask which.
    Ambiguous,
    NotFound,
    Unsupported,
}

/// What an executor hands back. `message` is spoken, so it is a short natural sentence: never a
/// status code, a path or markdown.
#[derive(Debug, Clone, PartialEq)]
pub struct ActionResult {
    pub status: Status,
    pub message: String,
}

impl ActionResult {
    pub fn ok(message: impl Into<String>) -> Self {
        Self {
            status: Status::Ok,
            message: message.into(),
        }
    }
    pub fn failed(message: impl Into<String>) -> Self {
        Self {
            status: Status::Failed,
            message: message.into(),
        }
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: Status::NotFound,
            message: message.into(),
        }
    }
    pub fn ambiguous(message: impl Into<String>) -> Self {
        Self {
            status: Status::Ambiguous,
            message: message.into(),
        }
    }
    pub fn blocked(message: impl Into<String>) -> Self {
        Self {
            status: Status::Blocked,
            message: message.into(),
        }
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self {
            status: Status::Unsupported,
            message: message.into(),
        }
    }
    pub fn is_ok(&self) -> bool {
        self.status == Status::Ok
    }
}
