//! Shared helpers for CLI brains, and [`CustomCliBrain`]: any command-line AI that takes a
//! prompt and prints an answer can be a Kayra brain, declared in `config.toml`:
//!
//! ```toml
//! [[brain.custom]]
//! name = "mytool"
//! command = "mytool"
//! args = ["--print", "{prompt}"]   # {prompt} is replaced; without it the prompt goes to stdin
//! ```
//!
//! A custom brain only talks: it gets no tools, so it can answer questions but cannot act on
//! the PC. Use Claude or Codex when the brain should operate the computer.

use crate::{BoxFuture, Brain, BrainError, BrainEvent, SentenceSplitter, TurnRequest};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

/// Finds a CLI by base name: PATH first (`.exe`, `.cmd`, bare on Windows), then the usual
/// per-user install folders (`%USERPROFILE%\.local\bin`, `%APPDATA%\npm`).
pub fn find_on_path(base: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        vec![
            format!("{base}.exe"),
            format!("{base}.cmd"),
            base.to_owned(),
        ]
    } else {
        vec![base.to_owned()]
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(Path::new(&home).join(".local").join("bin"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        dirs.push(Path::new(&appdata).join("npm"));
    }
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

/// One prompt text for brains that start fresh each turn: persona, recent history, question.
pub fn full_prompt(system: &str, request: &TurnRequest) -> String {
    let mut out = String::from(system);
    let memory = crate::memory_block(&request.memory);
    if !memory.is_empty() {
        out.push_str("\n\n");
        out.push_str(&memory);
    }
    if !request.history.is_empty() {
        out.push_str("\n\nEarlier in this conversation:\n");
        for (u, a) in &request.history {
            out.push_str(&format!("User: {u}\nKayra: {a}\n"));
        }
    }
    out.push_str(&format!("\nThe user says: {}", request.text));
    out
}

/// Builds a hidden-window command (no console flashing up on Windows).
pub fn quiet_command(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd
}

/// A talk-only brain that runs any CLI and speaks what it prints.
pub struct CustomCliBrain {
    name: String,
    command: String,
    args: Vec<String>,
    system_prompt: String,
}

impl CustomCliBrain {
    pub fn new(name: &str, command: &str, args: Vec<String>, system_prompt: &str) -> Self {
        Self {
            name: name.to_owned(),
            command: command.to_owned(),
            args,
            system_prompt: system_prompt.to_owned(),
        }
    }
}

impl Brain for CustomCliBrain {
    fn name(&self) -> &str {
        &self.name
    }

    fn turn<'a>(
        &'a self,
        request: TurnRequest,
        events: UnboundedSender<BrainEvent>,
    ) -> BoxFuture<'a, Result<(), BrainError>> {
        Box::pin(async move {
            let exe = find_on_path(&self.command).unwrap_or_else(|| PathBuf::from(&self.command));
            let prompt = full_prompt(&self.system_prompt, &request);
            let uses_placeholder = self.args.iter().any(|a| a.contains("{prompt}"));
            let args: Vec<String> = self
                .args
                .iter()
                .map(|a| a.replace("{prompt}", &prompt))
                .collect();
            let mut cmd = quiet_command(&exe);
            cmd.args(&args);
            let mut child = cmd.spawn().map_err(|_| BrainError::Missing)?;
            if let Some(mut stdin) = child.stdin.take()
                && !uses_placeholder
            {
                let _ = stdin.write_all(prompt.as_bytes()).await;
            }
            let out = child
                .wait_with_output()
                .await
                .map_err(|e| BrainError::Crashed(e.to_string()))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr)
                    .chars()
                    .take(200)
                    .collect::<String>();
                let _ = events.send(BrainEvent::Done);
                return Err(BrainError::Crashed(err));
            }
            let mut splitter = SentenceSplitter::default();
            for s in splitter.push(&String::from_utf8_lossy(&out.stdout)) {
                let _ = events.send(BrainEvent::Sentence(s));
            }
            if let Some(rest) = splitter.finish() {
                let _ = events.send(BrainEvent::Sentence(rest));
            }
            let _ = events.send(BrainEvent::Done);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_carries_history() {
        let p = full_prompt(
            "Be brief.",
            &TurnRequest {
                text: "and now?".into(),
                history: vec![("hi".into(), "hello".into())],
                memory: vec![],
            },
        );
        assert!(p.starts_with("Be brief."));
        assert!(p.contains("User: hi\nKayra: hello"));
        assert!(p.ends_with("The user says: and now?"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn custom_cli_speaks_stdout() {
        let brain = CustomCliBrain::new(
            "echo",
            "sh",
            vec!["-c".into(), "echo 'Hi there. Bye'".into()],
            "",
        );
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        brain
            .turn(
                TurnRequest {
                    text: "x".into(),
                    history: vec![],
                    memory: vec![],
                },
                tx,
            )
            .await
            .unwrap();
        assert_eq!(
            rx.recv().await,
            Some(BrainEvent::Sentence("Hi there.".into()))
        );
        assert_eq!(rx.recv().await, Some(BrainEvent::Sentence("Bye".into())));
    }
}
