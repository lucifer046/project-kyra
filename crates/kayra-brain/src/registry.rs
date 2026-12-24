//! Choosing brains from `config.toml`.
//!
//! ```toml
//! [brain]
//! primary = "claude"          # claude | codex | freebuff | the name of a [[brain.custom]]
//! fallbacks = ["codex"]       # tried in order when the one before is missing or at its limit
//!
//! [brain.claude]
//! model = "haiku"
//!
//! [brain.codex]
//! model = ""                  # empty: Codex's default
//!
//! [[brain.custom]]
//! name = "mytool"
//! command = "mytool"
//! args = ["--print", "{prompt}"]
//! ```
//!
//! To add a new kind of brain: implement [`Brain`] in its own module (see `codex.rs` for a
//! per-turn CLI, `claude.rs` for a warm streaming process), add its settings struct here, and
//! add one arm to `build_one`. Nothing outside this crate changes.

use crate::claude::{ClaudeBrain, ClaudeConfig, KAYRA_SYSTEM_PROMPT};
use crate::cli::CustomCliBrain;
use crate::codex::CodexBrain;
use crate::freebuff::FreebuffBrain;
use crate::{BoxFuture, Brain, BrainError, BrainEvent, TurnRequest};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrainSettings {
    pub primary: String,
    pub fallbacks: Vec<String>,
    pub claude: ModelSettings,
    pub codex: ModelSettings,
    pub freebuff: ModelSettings,
    pub custom: Vec<CustomCliSettings>,
}

impl Default for BrainSettings {
    fn default() -> Self {
        Self {
            primary: "claude".into(),
            fallbacks: Vec::new(),
            claude: ModelSettings {
                model: "haiku".into(),
                exe: None,
            },
            codex: ModelSettings::default(),
            freebuff: ModelSettings::default(),
            custom: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelSettings {
    pub model: String,
    /// Full path to the CLI if it isn't on PATH.
    pub exe: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomCliSettings {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}

/// What every brain needs from Kayra.
#[derive(Debug, Clone)]
pub struct BrainContext {
    /// Working folder for brains (`%LOCALAPPDATA%\Kayra\brain`).
    pub workdir: PathBuf,
    /// MCP config file for Claude.
    pub mcp_config: Option<PathBuf>,
    /// kayra.exe, for brains that take MCP server settings directly (Codex).
    pub kayra_exe: Option<PathBuf>,
}

fn build_one(name: &str, s: &BrainSettings, ctx: &BrainContext) -> Option<Arc<dyn Brain>> {
    Some(match name {
        "claude" => {
            let mut cfg = ClaudeConfig::new(ctx.workdir.join("claude"), ctx.mcp_config.clone());
            if !s.claude.model.is_empty() {
                cfg.model = s.claude.model.clone();
            }
            cfg.exe = s.claude.exe.clone();
            Arc::new(ClaudeBrain::new(cfg))
        }
        "codex" => Arc::new(CodexBrain {
            exe: s.codex.exe.clone(),
            model: s.codex.model.clone(),
            workdir: ctx.workdir.join("codex"),
            kayra_exe: ctx.kayra_exe.clone(),
            system_prompt: KAYRA_SYSTEM_PROMPT.into(),
        }),
        "freebuff" => Arc::new(FreebuffBrain::new(
            s.freebuff.exe.clone(),
            KAYRA_SYSTEM_PROMPT,
        )),
        other => {
            let c = s.custom.iter().find(|c| c.name == other)?;
            Arc::new(CustomCliBrain::new(
                &c.name,
                &c.command,
                c.args.clone(),
                KAYRA_SYSTEM_PROMPT,
            ))
        }
    })
}

/// Builds the configured brain: the primary alone, or a [`FallbackBrain`] chain. Unknown
/// names are skipped with a warning; with nothing valid, Claude is used.
pub fn build_brain(settings: &BrainSettings, ctx: &BrainContext) -> Arc<dyn Brain> {
    let mut chain: Vec<Arc<dyn Brain>> = Vec::new();
    for name in std::iter::once(&settings.primary).chain(settings.fallbacks.iter()) {
        match build_one(name, settings, ctx) {
            Some(b) => chain.push(b),
            None => tracing::warn!(brain = %name, "unknown brain in config, skipped"),
        }
    }
    if chain.is_empty() {
        chain.push(
            build_one("claude", &BrainSettings::default(), ctx).expect("claude always builds"),
        );
    }
    if chain.len() == 1 {
        chain.remove(0)
    } else {
        Arc::new(FallbackBrain::new(chain))
    }
}

/// Tries brains in order. Moves on only when a brain couldn't start answering (missing,
/// unsupported, at its limit) and has not said anything yet.
pub struct FallbackBrain {
    chain: Vec<Arc<dyn Brain>>,
}

impl FallbackBrain {
    pub fn new(chain: Vec<Arc<dyn Brain>>) -> Self {
        Self { chain }
    }
}

impl Brain for FallbackBrain {
    fn name(&self) -> &str {
        self.chain.first().map(|b| b.name()).unwrap_or("none")
    }

    fn turn<'a>(
        &'a self,
        request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>> {
        Box::pin(async move {
            let mut last = Err(BrainError::Missing);
            for brain in &self.chain {
                // Buffer this brain's events so a failed attempt leaves no stray "Done".
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                let result = brain.turn(request.clone(), tx).await;
                let mut buffered = Vec::new();
                while let Ok(e) = rx.try_recv() {
                    buffered.push(e);
                }
                let spoke = buffered
                    .iter()
                    .any(|e| matches!(e, BrainEvent::Sentence(_)));
                let retry = matches!(
                    result,
                    Err(BrainError::Missing
                        | BrainError::Unsupported(_)
                        | BrainError::Limit { .. })
                );
                if retry && !spoke {
                    tracing::info!(brain = brain.name(), error = ?result, "trying the next brain");
                    last = result;
                    continue;
                }
                for e in buffered {
                    let _ = events.send(e);
                }
                return result;
            }
            let _ = events.send(BrainEvent::Done);
            last
        })
    }

    fn interrupt(&self) {
        self.chain.iter().for_each(|b| b.interrupt());
    }

    fn maintain(&self) {
        self.chain.iter().for_each(|b| b.maintain());
    }

    fn warm(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            if let Some(first) = self.chain.first() {
                first.warm().await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NoBrain;

    struct Failing(BrainError);
    impl Brain for Failing {
        fn name(&self) -> &str {
            "failing"
        }
        fn turn<'a>(
            &'a self,
            _r: TurnRequest,
            events: UnboundedSender<BrainEvent>,
        ) -> BoxFuture<'a, Result<(), BrainError>> {
            Box::pin(async move {
                let _ = events.send(BrainEvent::Done);
                Err(self.0.clone())
            })
        }
    }

    #[tokio::test]
    async fn falls_back_when_missing() {
        let chain = FallbackBrain::new(vec![
            Arc::new(Failing(BrainError::Missing)),
            Arc::new(NoBrain),
        ]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        chain.turn(TurnRequest::default(), tx).await.unwrap();
        assert!(
            matches!(rx.recv().await, Some(BrainEvent::Sentence(_))),
            "second brain answered"
        );
    }

    #[tokio::test]
    async fn does_not_fall_back_on_crash() {
        let chain = FallbackBrain::new(vec![
            Arc::new(Failing(BrainError::Crashed("x".into()))),
            Arc::new(NoBrain),
        ]);
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        assert!(matches!(
            chain.turn(TurnRequest::default(), tx).await,
            Err(BrainError::Crashed(_))
        ));
    }

    #[test]
    fn settings_parse_with_defaults() {
        let s: BrainSettings = toml::from_str(
            "primary = \"codex\"\nfallbacks = [\"claude\"]\n[codex]\nmodel = \"gpt-5-codex\"",
        )
        .unwrap();
        assert_eq!(s.primary, "codex");
        assert_eq!(s.claude.model, "haiku");
        assert_eq!(s.codex.model, "gpt-5-codex");
    }

    #[test]
    fn builds_named_brains() {
        let ctx = BrainContext {
            workdir: std::env::temp_dir(),
            mcp_config: None,
            kayra_exe: None,
        };
        let mut s = BrainSettings::default();
        assert_eq!(build_brain(&s, &ctx).name(), "claude");
        s.primary = "codex".into();
        s.fallbacks = vec!["claude".into(), "nonsense".into()];
        assert_eq!(build_brain(&s, &ctx).name(), "codex");
    }
}
