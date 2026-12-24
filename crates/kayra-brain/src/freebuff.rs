//! Freebuff as a Kayra brain, once it can run headless.
//!
//! As of December 2026 Freebuff's CLI is a terminal UI only: `-p`, `--print` and `--json` are
//! rejected (open feature request on its GitHub). Kayra will not drive its terminal UI through
//! a fake terminal: that breaks with every update and its in-app ads would end up in answers.
//!
//! So this adapter probes `freebuff --help` and switches itself on only when a print/headless
//! flag appears. Until then a turn returns [`BrainError::Unsupported`], and a configured
//! fallback brain answers instead. When Freebuff ships headless mode, check its output format
//! and, if it streams JSON, replace the plain-text path in `turn` with a parser like Codex's.

use crate::cli::{CustomCliBrain, find_on_path};
use crate::{BoxFuture, Brain, BrainError, BrainEvent, TurnRequest};
use std::path::PathBuf;
use std::sync::Mutex;
use tokio::sync::mpsc::UnboundedSender;

pub struct FreebuffBrain {
    pub exe: Option<PathBuf>,
    pub system_prompt: String,
    /// The flag found by the probe, cached ("-p" or "--print"). `Some(None)` = probed, none.
    print_flag: Mutex<Option<Option<String>>>,
}

impl FreebuffBrain {
    pub fn new(exe: Option<PathBuf>, system_prompt: &str) -> Self {
        Self {
            exe,
            system_prompt: system_prompt.to_owned(),
            print_flag: Mutex::new(None),
        }
    }

    /// Reads `--help` text and returns the headless flag it offers, if any.
    pub fn detect_print_flag(help: &str) -> Option<String> {
        let h = help.to_lowercase();
        if h.contains("--print") {
            Some("--print".into())
        } else if h
            .lines()
            .any(|l| l.trim_start().starts_with("-p,") || l.trim_start().starts_with("-p "))
        {
            Some("-p".into())
        } else if h.contains("--headless") {
            Some("--headless".into())
        } else {
            None
        }
    }

    async fn probe(&self) -> Result<String, BrainError> {
        if let Some(cached) = self.print_flag.lock().expect("probe cache").clone() {
            return cached.ok_or_else(Self::unsupported);
        }
        let exe = self
            .exe
            .clone()
            .or_else(|| find_on_path("freebuff"))
            .ok_or(BrainError::Missing)?;
        let out = tokio::process::Command::new(&exe)
            .arg("--help")
            .output()
            .await
            .map_err(|_| BrainError::Missing)?;
        let help = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let flag = Self::detect_print_flag(&help);
        *self.print_flag.lock().expect("probe cache") = Some(flag.clone());
        flag.ok_or_else(Self::unsupported)
    }

    fn unsupported() -> BrainError {
        BrainError::Unsupported(
            "Freebuff can't answer for me yet because it has no headless mode.".into(),
        )
    }
}

impl Brain for FreebuffBrain {
    fn name(&self) -> &str {
        "freebuff"
    }

    fn turn<'a>(
        &'a self,
        request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>> {
        Box::pin(async move {
            let flag = match self.probe().await {
                Ok(flag) => flag,
                Err(e) => {
                    let _ = events.send(BrainEvent::Done);
                    return Err(e);
                }
            };
            let command = self
                .exe
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "freebuff".into());
            CustomCliBrain::new(
                "freebuff",
                &command,
                vec![flag, "{prompt}".into()],
                &self.system_prompt,
            )
            .turn(request, events)
            .await
        })
    }

    /// Re-probe now and then, so a Freebuff update that adds headless mode is picked up.
    fn maintain(&self) {
        if let Ok(mut cache) = self.print_flag.try_lock() {
            if matches!(*cache, Some(None)) {
                *cache = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_flags_in_help() {
        assert_eq!(
            FreebuffBrain::detect_print_flag("Usage: freebuff [options]\n  --version"),
            None
        );
        assert_eq!(
            FreebuffBrain::detect_print_flag("  -p, --print  Print and exit"),
            Some("--print".into())
        );
        assert_eq!(
            FreebuffBrain::detect_print_flag("  -p <prompt>  run once"),
            Some("-p".into())
        );
    }

    #[tokio::test]
    async fn missing_freebuff_is_reported() {
        let brain = FreebuffBrain::new(Some(PathBuf::from("/no/such/freebuff")), "");
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert_eq!(
            brain.turn(TurnRequest::default(), tx).await,
            Err(BrainError::Missing)
        );
    }
}
