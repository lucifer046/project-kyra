//! Open Browser Use as a child process: `open-browser-use mcp`, one JSON-RPC message per line.
//! Kyra uses only its `call` tool, which passes a method to OBU's Chrome extension.
//!
//! OBU works on tabs that belong to a "session", shown in Chrome as a tab group. Kyra borrows
//! your tab for a job (it joins a group called Kyra) and gives it back ([`Obu::release`]).
//! `finalizeTabs` closes the tabs a session *created* and only lets go of the ones it
//! *claimed*, so Kyra claims every tab it opens and nothing of yours is closed behind it.

use crate::{BrowserError, BrowserSettings};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const SESSION: &str = "kyra";

struct Process {
    _child: Child, // killed when dropped
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

pub(crate) struct Obu {
    settings: BrowserSettings,
    process: Option<Process>,
    next_id: u64,
    /// The tab Kyra has borrowed.
    held: Option<u64>,
    /// Tabs left over from a Kyra that ended without giving them back were let go.
    tidied: bool,
    last_used: Instant,
}

fn program_name() -> &'static str {
    if cfg!(windows) {
        "open-browser-use.exe"
    } else {
        "open-browser-use"
    }
}

/// Where an npm package folder keeps the program for this PC. (npm's own `obu.cmd` starts it
/// through Node; running it directly needs no Node and no console window.)
fn in_npm_folder(folder: &Path) -> PathBuf {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "amd64"
    };
    folder
        .join("node_modules")
        .join("open-browser-use")
        .join("native")
        .join(format!("{os}-{arch}"))
        .join(program_name())
}

fn find_in(folders: impl Iterator<Item = PathBuf>) -> Option<PathBuf> {
    folders
        .flat_map(|dir| [in_npm_folder(&dir), dir.join(program_name())])
        .find(|p| p.is_file())
}

/// The Open Browser Use program: the one in the settings, else npm's, else one on PATH.
pub fn find_program(settings: &BrowserSettings) -> Option<PathBuf> {
    let chosen = settings.command.trim();
    if !chosen.is_empty() {
        return Some(PathBuf::from(chosen)).filter(|p| p.is_file());
    }
    let npm = std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("npm"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_in(
        npm.into_iter()
            .chain(std::env::split_paths(&path))
            .filter(|p| p.is_absolute()),
    )
}

fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.kill_on_drop(true).stderr(Stdio::null());
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// OBU's own error text, sorted into the few cases Kyra can explain.
fn sort_error(text: &str) -> BrowserError {
    let lower = text.to_lowercase();
    if lower.contains("timed out") || lower.contains("i/o timeout") {
        BrowserError::Timeout
    } else if lower.contains("socket") || lower.contains("no connected") {
        BrowserError::NotConnected
    } else if lower == "eof" || lower.contains("connection reset") || lower.contains("forcibly") {
        BrowserError::Disconnected
    } else {
        BrowserError::Chrome(text.to_owned())
    }
}

/// The answer of the `call` tool: OBU wraps the extension's own JSON-RPC answer.
fn unwrap_answer(answer: &Value) -> Result<Value, BrowserError> {
    if let Some(e) = answer["error"]["message"].as_str() {
        return Err(sort_error(e));
    }
    let result = &answer["result"];
    if result["isError"] == true {
        return Err(sort_error(
            result["content"][0]["text"].as_str().unwrap_or(""),
        ));
    }
    let inner = &result["structuredContent"];
    match inner["error"]["message"].as_str() {
        Some(e) => Err(sort_error(e)),
        None => Ok(inner["result"].clone()),
    }
}

impl Obu {
    pub(crate) fn new(settings: BrowserSettings) -> Self {
        Self {
            settings,
            process: None,
            next_id: 1,
            held: None,
            tidied: false,
            last_used: Instant::now(),
        }
    }

    fn timeout(&self) -> Duration {
        Duration::from_secs(self.settings.timeout_seconds.clamp(1, 120))
    }

    fn start(&mut self) -> Result<(), BrowserError> {
        let program = find_program(&self.settings).ok_or(BrowserError::NotInstalled)?;
        let mut c = command(&program);
        c.args(["mcp", "--session-id", SESSION, "--timeout"])
            .arg(format!("{}s", self.timeout().as_secs()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        let profile = self.settings.profile.trim();
        if !profile.is_empty() {
            c.args(["--profile", profile]);
        }
        let mut child = c.spawn().map_err(|e| {
            tracing::warn!(error = %e, program = %program.display(), "Open Browser Use did not start");
            BrowserError::NotInstalled
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(BrowserError::Disconnected);
        };
        self.process = Some(Process {
            _child: child,
            stdin,
            lines: BufReader::new(stdout).lines(),
        });
        Ok(())
    }

    /// One message to OBU and its answer.
    async fn exchange(&mut self, method: &str, params: Value) -> Result<Value, BrowserError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut line =
            json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
        line.push('\n');
        // A little longer than OBU's own limit, so its answer wins.
        let limit = self.timeout() + Duration::from_secs(3);
        let process = self.process.as_mut().ok_or(BrowserError::Disconnected)?;
        let answer = tokio::time::timeout(limit, async {
            process.stdin.write_all(line.as_bytes()).await.ok()?;
            process.stdin.flush().await.ok()?;
            while let Ok(Some(line)) = process.lines.next_line().await {
                // Another id is the late answer to a command that was given up on.
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && v["id"] == id
                {
                    return Some(v);
                }
            }
            None
        })
        .await;
        match answer {
            Ok(Some(v)) => Ok(v),
            Ok(None) => {
                self.process = None;
                Err(BrowserError::Disconnected)
            }
            Err(_) => {
                self.process = None;
                Err(BrowserError::Timeout)
            }
        }
    }

    /// Calls a method of OBU's Chrome extension.
    pub(crate) async fn rpc(&mut self, method: &str, params: Value) -> Result<Value, BrowserError> {
        self.last_used = Instant::now();
        if self.process.is_none() {
            self.start()?;
            self.exchange(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": { "name": "kyra", "version": env!("CARGO_PKG_VERSION") }
                }),
            )
            .await?;
        }
        let call = json!({ "name": "call", "arguments": { "method": method, "params": params } });
        let answer = self.exchange("tools/call", call).await?;
        self.last_used = Instant::now();
        unwrap_answer(&answer)
    }

    pub(crate) fn holds_a_tab(&self) -> bool {
        self.held.is_some()
    }

    pub(crate) fn idle_for(&self) -> Duration {
        self.last_used.elapsed()
    }

    /// Borrows a tab for the next steps.
    pub(crate) async fn hold(&mut self, tab: u64) -> Result<(), BrowserError> {
        if self.held == Some(tab) {
            match self.rpc("attach", json!({ "tabId": tab })).await {
                // You dragged it out of the group: borrow it again.
                Err(BrowserError::Chrome(e)) if e.contains("not part of") => {}
                done => return done.map(|_| ()),
            }
        }
        self.release().await;
        if !self.tidied {
            self.rpc("finalizeTabs", json!({ "keep": [] })).await?;
            self.tidied = true;
        }
        self.rpc("nameSession", json!({ "name": "Kyra" })).await?;
        self.rpc("claimUserTab", json!({ "tabId": tab })).await?;
        self.held = Some(tab);
        let attached = self.rpc("attach", json!({ "tabId": tab })).await;
        if attached.is_err() {
            self.release().await;
        }
        attached.map(|_| ())
    }

    /// Gives the borrowed tab back: out of the group, and Chrome's debugging bar goes away.
    pub(crate) async fn release(&mut self) {
        if self.held.take().is_some()
            && let Err(e) = self.rpc("finalizeTabs", json!({ "keep": [] })).await
        {
            tracing::debug!(error = %e, "tab not given back");
            self.tidied = false; // try again before the next job
        }
    }

    /// A new tab, borrowed.
    pub(crate) async fn create(&mut self) -> Result<u64, BrowserError> {
        self.release().await;
        self.rpc("nameSession", json!({ "name": "Kyra" })).await?;
        let tab = self.rpc("createTab", json!({})).await?;
        // Claimed like any other by hold(), so giving it back doesn't close it.
        let id = tab["id"]
            .as_u64()
            .ok_or_else(|| BrowserError::Chrome("no new tab".into()))?;
        self.rpc("claimUserTab", json!({ "tabId": id })).await?;
        self.held = Some(id);
        self.rpc("attach", json!({ "tabId": id })).await?;
        Ok(id)
    }

    /// A Chrome DevTools command on the borrowed tab.
    pub(crate) async fn cdp(&mut self, method: &str, params: Value) -> Result<Value, BrowserError> {
        let tab = self.held.ok_or(BrowserError::Disconnected)?;
        let limit = self.timeout().as_millis() as u64;
        self.rpc(
            "executeCdp",
            json!({
                "target": { "tabId": tab },
                "method": method,
                "commandParams": params,
                "timeoutMs": limit.saturating_sub(500).max(500)
            }),
        )
        .await
    }

    pub(crate) async fn set_up(&self) -> Result<(), BrowserError> {
        let program = find_program(&self.settings).ok_or(BrowserError::NotInstalled)?;
        let run = command(&program)
            .arg("setup")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status();
        match tokio::time::timeout(Duration::from_secs(60), run).await {
            Ok(Ok(status)) if status.success() => Ok(()),
            Ok(_) => Err(BrowserError::Chrome("its set-up failed".into())),
            Err(_) => Err(BrowserError::Timeout),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_errors() {
        let ok = json!({ "id": 1, "result": { "isError": false, "structuredContent": { "id": "cli-1", "result": [{ "id": 5 }] } } });
        assert_eq!(unwrap_answer(&ok).unwrap()[0]["id"], 5);
        let page = json!({ "id": 1, "result": { "isError": false, "structuredContent": { "error": { "code": -32000, "message": "No tab with id: 9." } } } });
        assert_eq!(
            unwrap_answer(&page),
            Err(BrowserError::Chrome("No tab with id: 9.".into()))
        );
        // OBU 1.1.0's words when Chrome is closed or has no extension.
        let off = json!({ "id": 1, "result": { "isError": true, "content": [{ "type": "text", "text": "socket not provided and active socket registry is unavailable; no connectable socket found by scanning" }] } });
        assert_eq!(unwrap_answer(&off), Err(BrowserError::NotConnected));
        assert_eq!(
            sort_error("Timed out after 14500ms waiting for CDP command."),
            BrowserError::Timeout
        );
    }

    #[test]
    fn finds_npms_program() {
        let dir = std::env::temp_dir().join(format!("kyra-obu-{}", std::process::id()));
        let exe = in_npm_folder(&dir);
        assert_eq!(find_in([dir.clone()].into_iter()), None);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        assert_eq!(find_in([dir.clone()].into_iter()), Some(exe));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_wrong_path_is_not_installed() {
        let mut obu = Obu::new(BrowserSettings {
            command: "/no/such/open-browser-use".into(),
            ..Default::default()
        });
        assert_eq!(
            obu.rpc("getUserTabs", json!({})).await,
            Err(BrowserError::NotInstalled)
        );
    }
}
