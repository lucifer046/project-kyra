//! OpenAI Codex CLI as a Kayra brain, for people with a Codex subscription.
//!
//! Each turn runs `codex exec --json` (non-interactive) with the prompt on stdin and reads the
//! JSONL event stream: `item.completed` with an `agent_message` item carries the answer,
//! `mcp_tool_call` items are Kayra tool calls, `turn.completed` ends the turn, `turn.failed`
//! and `error` are failures. Kayra's tools are passed with `-c mcp_servers.kayra...` config
//! overrides, so Codex acts on the PC through the same MCP server and safety gate as Claude.
//!
//! Status: written from the Codex non-interactive docs (learn.chatgpt.com, checked
//! 2026-12-24) and tested with a fake `codex`; not yet run against the real CLI. The model
//! flag and config override syntax follow the Codex CLI reference; if a flag changes, fix it
//! in [`codex_args`] only. `kayra doctor` runs a test turn for whichever brain is primary.

use crate::cli::{find_on_path, full_prompt, quiet_command};
use crate::{BoxFuture, Brain, BrainError, BrainEvent, SentenceSplitter, TurnRequest};
use serde_json::Value;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;

pub struct CodexBrain {
    pub exe: Option<PathBuf>,
    /// Empty means Codex's own default model.
    pub model: String,
    pub workdir: PathBuf,
    /// Path to kayra.exe, for the `kayra mcp` tool server.
    pub kayra_exe: Option<PathBuf>,
    pub system_prompt: String,
}

/// TOML string literal for a `-c key=value` override.
fn toml_str(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Flags for one non-interactive, ephemeral, read-only Codex turn with Kayra's tools.
pub fn codex_args(model: &str, kayra_exe: Option<&std::path::Path>) -> Vec<String> {
    let mut args: Vec<String> = [
        "exec",
        "--json",
        "--ephemeral",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    if !model.is_empty() {
        args.push("-m".into());
        args.push(model.to_owned());
    }
    if let Some(exe) = kayra_exe {
        args.push("-c".into());
        args.push(format!(
            "mcp_servers.kayra.command={}",
            toml_str(&exe.display().to_string())
        ));
        args.push("-c".into());
        args.push("mcp_servers.kayra.args=[\"mcp\"]".into());
    }
    args.push("-".into()); // prompt from stdin
    args
}

/// What Kayra uses from one Codex JSONL line.
#[derive(Debug, Clone, PartialEq)]
pub enum CodexLine {
    Message(String),
    ToolCall { name: String, input: String },
    Completed,
    Failed(String),
    Other,
}

pub fn parse_codex_line(line: &str) -> CodexLine {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return CodexLine::Other;
    };
    match v["type"].as_str().unwrap_or("") {
        "item.completed" | "item.started" => {
            let item = &v["item"];
            match item["type"].as_str().unwrap_or("") {
                "agent_message" if v["type"] == "item.completed" => {
                    CodexLine::Message(item["text"].as_str().unwrap_or("").to_owned())
                }
                "mcp_tool_call" if v["type"] == "item.started" => CodexLine::ToolCall {
                    name: item["tool"]
                        .as_str()
                        .or(item["name"].as_str())
                        .unwrap_or("")
                        .to_owned(),
                    input: item["arguments"].to_string(),
                },
                _ => CodexLine::Other,
            }
        }
        "turn.completed" => CodexLine::Completed,
        "turn.failed" => CodexLine::Failed(
            v["error"]["message"]
                .as_str()
                .or(v["error"].as_str())
                .unwrap_or("turn failed")
                .to_owned(),
        ),
        "error" => CodexLine::Failed(v["message"].as_str().unwrap_or("error").to_owned()),
        _ => CodexLine::Other,
    }
}

fn classify(text: &str) -> BrainError {
    let t = text.to_lowercase();
    if t.contains("limit") || t.contains("quota") {
        BrainError::Limit { resets_at: None }
    } else if t.contains("login") || t.contains("auth") || t.contains("api key") {
        BrainError::Missing
    } else if t.contains("network") || t.contains("connection") || t.contains("offline") {
        BrainError::Offline
    } else {
        BrainError::Crashed(text.chars().take(200).collect())
    }
}

impl Brain for CodexBrain {
    fn name(&self) -> &str {
        "codex"
    }

    fn turn<'a>(
        &'a self,
        request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>> {
        Box::pin(async move {
            let exe = self
                .exe
                .clone()
                .or_else(|| find_on_path("codex"))
                .ok_or(BrainError::Missing)?;
            let _ = std::fs::create_dir_all(&self.workdir);
            let mut cmd = quiet_command(&exe);
            cmd.args(codex_args(&self.model, self.kayra_exe.as_deref()))
                .current_dir(&self.workdir);
            let mut child = cmd.spawn().map_err(|_| BrainError::Missing)?;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin
                    .write_all(full_prompt(&self.system_prompt, &request).as_bytes())
                    .await;
                drop(stdin); // end of prompt
            }
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| BrainError::Crashed("no stdout".into()))?;
            let mut lines = BufReader::new(stdout).lines();
            let mut splitter = SentenceSplitter::default();
            let mut result = Err(BrainError::Crashed("Codex ended without an answer".into()));
            while let Ok(Some(line)) = lines.next_line().await {
                match parse_codex_line(&line) {
                    CodexLine::Message(text) => {
                        for s in splitter.push(&format!("{text} ")) {
                            let _ = events.send(BrainEvent::Sentence(s));
                        }
                    }
                    CodexLine::ToolCall { name, input } => {
                        let _ = events.send(BrainEvent::ToolUse { name, input });
                    }
                    CodexLine::Completed => {
                        result = Ok(());
                        break;
                    }
                    CodexLine::Failed(msg) => {
                        result = Err(classify(&msg));
                        break;
                    }
                    CodexLine::Other => {}
                }
            }
            if let Some(rest) = splitter.finish() {
                let _ = events.send(BrainEvent::Sentence(rest));
            }
            let _ = child.wait().await;
            let _ = events.send(BrainEvent::Done);
            result
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_are_headless_and_carry_tools() {
        let args = codex_args(
            "gpt-5-codex",
            Some(std::path::Path::new("C:\\Kayra\\kayra.exe")),
        );
        let joined = args.join(" ");
        assert!(joined.starts_with("exec --json --ephemeral"));
        assert!(joined.contains("--sandbox read-only"));
        assert!(joined.contains("mcp_servers.kayra.command=\"C:\\\\Kayra\\\\kayra.exe\""));
        assert_eq!(args.last().unwrap(), "-");
    }

    #[test]
    fn parses_documented_events() {
        let msg = r#"{"type":"item.completed","item":{"id":"item_3","type":"agent_message","text":"Done."}}"#;
        assert_eq!(parse_codex_line(msg), CodexLine::Message("Done.".into()));
        assert_eq!(
            parse_codex_line(r#"{"type":"turn.completed","usage":{}}"#),
            CodexLine::Completed
        );
        assert!(matches!(
            parse_codex_line(r#"{"type":"turn.failed","error":{"message":"usage limit"}}"#),
            CodexLine::Failed(_)
        ));
        assert_eq!(
            parse_codex_line(r#"{"type":"thread.started","thread_id":"x"}"#),
            CodexLine::Other
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn fake_codex_turn() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("kayra-fake-codex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("codex");
        std::fs::write(
            &script,
            "#!/bin/sh\ncat > /dev/null\necho '{\"type\":\"thread.started\"}'\necho '{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"Opened it. Anything else?\"}}'\necho '{\"type\":\"turn.completed\"}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let brain = CodexBrain {
            exe: Some(script),
            model: String::new(),
            workdir: dir.clone(),
            kayra_exe: None,
            system_prompt: String::new(),
        };
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        brain
            .turn(
                TurnRequest {
                    text: "open notepad".into(),
                    history: vec![],
                    memory: vec![],
                },
                tx,
            )
            .await
            .unwrap();
        assert_eq!(
            rx.recv().await,
            Some(BrainEvent::Sentence("Opened it.".into()))
        );
        assert_eq!(
            rx.recv().await,
            Some(BrainEvent::Sentence("Anything else?".into()))
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
