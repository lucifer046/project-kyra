//! Kayra's brain interface.
//!
//! Anything the local router doesn't know goes to a [`Brain`]. Milestone 2 adds the Claude
//! Code headless adapter (`claude -p` over stream-json, Kayra's tools through its own MCP
//! server). The trait is shaped for streaming from the start, so answers can be spoken
//! sentence by sentence while they are still being written. Another CLI, such as Freebuff
//! once it has a headless mode, plugs in by implementing the same trait.
//!
//! Brains available (choose in `config.toml` under `[brain]`, see [`BrainSettings`]):
//! * `claude`: Claude Code headless, the default and the only one used out of the box.
//! * `codex`: OpenAI Codex CLI (`codex exec --json`), for a Codex subscription.
//! * `freebuff`: switches itself on once Freebuff's CLI gains a print/headless mode.
//! * any custom CLI that prints an answer, declared under `[[brain.custom]]`.
//!
//! A brain that is missing, unsupported or at its limit hands the question to the next one in
//! `fallbacks`. Every brain reaches the PC only through Kayra's MCP tools and safety gate.

mod claude;
mod cli;
mod codex;
mod freebuff;
mod registry;
pub mod research;

pub use claude::{
    ClaudeBrain, ClaudeConfig, KAYRA_SYSTEM_PROMPT, StreamLine, claude_args, find_claude,
    parse_line,
};
pub use cli::{CustomCliBrain, find_on_path};
pub use codex::{CodexBrain, codex_args, parse_codex_line};
pub use freebuff::FreebuffBrain;
pub use registry::{BrainContext, BrainSettings, CustomCliSettings, FallbackBrain, build_brain};
pub use research::{ClaudeResearcher, Depth, ResearchSettings, Researcher};

use std::future::Future;
use std::pin::Pin;
use tokio::sync::mpsc::UnboundedSender;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One question for the brain, with the recent conversation carried in.
#[derive(Debug, Clone, Default)]
pub struct TurnRequest {
    pub text: String,
    /// Earlier exchanges, oldest first, as (user, assistant) pairs.
    pub history: Vec<(String, String)>,
    /// Facts the user asked Kayra to remember, oldest first.
    pub memory: Vec<String>,
}

/// The block that tells a brain what the user asked Kayra to remember. Empty without facts.
pub fn memory_block(memory: &[String]) -> String {
    if memory.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = memory.iter().map(|m| format!("- {m}")).collect();
    format!(
        "Things the user asked you to remember (their own words; use them when they help):\n{}",
        lines.join("\n")
    )
}

/// What a brain reports while it works.
#[derive(Debug, Clone, PartialEq)]
pub enum BrainEvent {
    /// A complete sentence, ready to speak.
    Sentence(String),
    /// The brain wants Kayra to run a tool. It still passes the safety gate.
    ToolUse { name: String, input: String },
    /// The turn ended.
    Done,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BrainError {
    #[error("Claude Code is not installed or not signed in")]
    Missing,
    #[error("no internet connection")]
    Offline,
    #[error("usage limit reached{}", .resets_at.as_deref().map(|r| format!(", resets at {r}")).unwrap_or_default())]
    Limit { resets_at: Option<String> },
    #[error("the brain stopped unexpectedly: {0}")]
    Crashed(String),
    #[error("interrupted")]
    Interrupted,
    #[error("{0}")]
    Unsupported(String),
}

impl BrainError {
    /// What Kayra says out loud for this error.
    pub fn spoken(&self) -> String {
        match self {
            BrainError::Missing => {
                "I need Claude Code to answer that. PC commands still work.".into()
            }
            BrainError::Offline => "I'm offline, so only PC commands work right now.".into(),
            BrainError::Limit { resets_at: Some(t) } => format!("My Claude limit resets at {t}."),
            BrainError::Limit { resets_at: None } => "I've reached my Claude limit for now.".into(),
            BrainError::Crashed(_) => "Something went wrong with my brain. Try that again.".into(),
            BrainError::Interrupted => String::new(),
            BrainError::Unsupported(why) => format!("{why} PC commands still work."),
        }
    }
}

/// A brain answers one turn at a time and streams events while it works.
pub trait Brain: Send + Sync {
    fn name(&self) -> &str;

    /// Runs one turn. Sends sentences and tool calls to `events` as they arrive and returns
    /// when the turn is over.
    fn turn<'a>(
        &'a self,
        request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>>;

    /// Stops the current turn as fast as possible (barge-in).
    fn interrupt(&self) {}

    /// Called about once a minute: close idle processes, refresh probes.
    fn maintain(&self) {}

    /// Starts the brain ahead of a question (on the wake word) where that saves time.
    fn warm(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// Used until the Claude adapter lands in milestone 2: says plainly that only PC commands
/// work for now.
#[derive(Debug, Default)]
pub struct NoBrain;

impl Brain for NoBrain {
    fn name(&self) -> &str {
        "none"
    }

    fn turn<'a>(
        &'a self,
        _request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>> {
        Box::pin(async move {
            let _ = events.send(BrainEvent::Sentence(
                "I don't know that one yet. Questions go to Claude from the next milestone; right now I handle PC commands.".into(),
            ));
            let _ = events.send(BrainEvent::Done);
            Ok(())
        })
    }
}

/// Splits streamed text into speakable sentences. Text that ends mid-sentence stays in the
/// buffer until more arrives or [`SentenceSplitter::finish`] is called.
#[derive(Debug, Default)]
pub struct SentenceSplitter {
    buffer: String,
}

impl SentenceSplitter {
    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buffer.push_str(delta);
        let mut out = Vec::new();
        loop {
            let chars: Vec<(usize, char)> = self.buffer.char_indices().collect();
            let mut cut = None;
            for (i, &(pos, c)) in chars.iter().enumerate() {
                let ends = matches!(c, '.' | '!' | '?' | '\n' | '।');
                if !ends {
                    continue;
                }
                // A sentence ends at punctuation followed by whitespace (or a newline itself),
                // so "3.5" and "e.g." in the middle of a word don't cut.
                let next = chars.get(i + 1).map(|&(_, n)| n);
                if c == '\n' || next.is_some_and(char::is_whitespace) {
                    cut = Some(pos + c.len_utf8());
                    break;
                }
            }
            let Some(cut) = cut else { break };
            let sentence = self.buffer[..cut].trim().to_owned();
            self.buffer = self.buffer[cut..].to_owned();
            if !sentence.is_empty() {
                out.push(sentence);
            }
        }
        out
    }

    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buffer).trim().to_owned();
        (!rest.is_empty()).then_some(rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_sentence_ends() {
        let mut s = SentenceSplitter::default();
        assert!(s.push("Mars has the tallest vol").is_empty());
        assert_eq!(
            s.push("cano. It is 3.5 times "),
            vec!["Mars has the tallest volcano."]
        );
        assert_eq!(
            s.push("taller than Everest! Wow"),
            vec!["It is 3.5 times taller than Everest!"]
        );
        assert_eq!(s.finish(), Some("Wow".into()));
    }

    #[test]
    fn errors_have_spoken_forms() {
        assert_eq!(
            BrainError::Limit {
                resets_at: Some("6:40 PM".into())
            }
            .spoken(),
            "My Claude limit resets at 6:40 PM."
        );
    }

    #[tokio::test]
    async fn no_brain_answers_once() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        NoBrain.turn(TurnRequest::default(), tx).await.unwrap();
        assert!(matches!(rx.recv().await, Some(BrainEvent::Sentence(_))));
        assert_eq!(rx.recv().await, Some(BrainEvent::Done));
    }
}
