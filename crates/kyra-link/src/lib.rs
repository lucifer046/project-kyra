//! The local link between Kyra's processes.
//!
//! `kyra.exe` (the core) listens on 127.0.0.1 on a random port and writes the port and a
//! random token to `%LOCALAPPDATA%\Kyra\core-endpoint.json`. Other Kyra processes connect:
//! `kyra-ui.exe` (dashboard, orb, command bar) and `kyra mcp` (tools for the brain).
//!
//! Wire format: one JSON object per line. Every request carries `token` and `op`:
//!
//! | op | fields | answer |
//! | --- | --- | --- |
//! | `tool` | `tool`, `args` | `{ok, text}` |
//! | `command` | `text` | `{ok, say, spoke}`; also streamed as events |
//! | `status` | | `{ok, status: Status}` |
//! | `actions` | `limit` | `{ok, actions: [ActionRow]}` |
//! | `info` | `what`: battery, system, volume, time, date | `{ok, text}` (read-only, not audited) |
//! | `show_ui` | `what`: orb, bar, dashboard | `{ok}`: false when no UI is connected |
//! | `push_to_talk` | | `{ok}` |
//! | `subscribe` | | `{ok}` then one `LinkEvent` per line until the connection closes |
//!
//! This crate is deliberately tiny (serde + tokio) so the UI stays light: it never links the
//! core, the hands or SQLite.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

pub fn endpoint_file(data_dir: &Path) -> PathBuf {
    data_dir.join("core-endpoint.json")
}

/// What the core publishes about itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EndpointInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

pub fn read_endpoint(data_dir: &Path) -> Option<EndpointInfo> {
    serde_json::from_str(&std::fs::read_to_string(endpoint_file(data_dir)).ok()?).ok()
}

/// The core's state, for the dashboard and the orb.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// idle | listening | thinking | speaking | asleep
    pub state: String,
    pub listening: bool,
    pub brain: String,
    pub version: String,
    /// Kyra starts when the user signs in to Windows.
    #[serde(default)]
    pub starts_with_windows: bool,
}

/// One safety-gate decision, for the Actions screen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionRow {
    pub at_unix: i64,
    pub source: String,
    pub action: String,
    pub risk: String,
    pub reason: String,
    pub outcome: String,
    pub message: String,
}

/// One saved routine, for the Routines screen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineRow {
    pub name: String,
    /// "every weekday at 09:00: open app outlook, then say ..."
    pub description: String,
    pub enabled: bool,
    pub once: bool,
}

/// The Routines screen's list, plus the file's mistake if it has one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineList {
    pub routines: Vec<RoutineRow>,
    pub error: Option<String>,
    /// Where the file is, for "Open routines.toml".
    pub path: Option<String>,
}

/// Events streamed to subscribers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum LinkEvent {
    State {
        state: String,
    },
    Heard {
        text: String,
    },
    Said {
        text: String,
    },
    Action {
        key: String,
        risk: String,
        outcome: String,
    },
    Microphone {
        open: bool,
    },
    Timer {
        label: String,
    },
    /// Show a UI surface: "orb", "bar" or "dashboard".
    ShowUi {
        what: String,
    },
    Quit,
}

/// A request/response connection to the core.
pub struct CoreClient {
    lines: Lines<BufReader<OwnedReadHalf>>,
    write: OwnedWriteHalf,
    token: String,
}

impl CoreClient {
    /// Connects if Kyra is running; `None` otherwise.
    pub async fn connect(data_dir: &Path) -> Option<Self> {
        let info = read_endpoint(data_dir)?;
        let stream = TcpStream::connect(("127.0.0.1", info.port)).await.ok()?;
        let (read, write) = stream.into_split();
        Some(Self {
            lines: BufReader::new(read).lines(),
            write,
            token: info.token,
        })
    }

    /// Sends one request (token added) and reads one answer line.
    pub async fn request(&mut self, mut body: Value) -> Result<Value, String> {
        body["token"] = json!(self.token);
        let mut line = body.to_string();
        line.push('\n');
        self.write
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "Kyra stopped while I was asking it.".to_owned())?;
        let answer = self
            .lines
            .next_line()
            .await
            .ok()
            .flatten()
            .ok_or_else(|| "Kyra stopped before answering.".to_owned())?;
        serde_json::from_str(&answer).map_err(|_| "Kyra sent an answer I couldn't read.".to_owned())
    }

    fn text_result(v: Value) -> Result<String, String> {
        let text = v["text"].as_str().unwrap_or("").to_owned();
        if v["ok"].as_bool() == Some(true) {
            Ok(text)
        } else {
            Err(text)
        }
    }

    pub async fn call_tool(&mut self, tool: &str, args: &Value) -> Result<String, String> {
        Self::text_result(
            self.request(json!({ "op": "tool", "tool": tool, "args": args }))
                .await?,
        )
    }

    /// Runs a typed command as if it were typed in Kyra's console.
    pub async fn command(&mut self, text: &str) -> Result<String, String> {
        let v = self
            .request(json!({ "op": "command", "text": text }))
            .await?;
        Ok(v["say"].as_str().unwrap_or("").to_owned())
    }

    pub async fn status(&mut self) -> Result<Status, String> {
        let v = self.request(json!({ "op": "status" })).await?;
        serde_json::from_value(v["status"].clone()).map_err(|e| e.to_string())
    }

    pub async fn actions(&mut self, limit: u32) -> Result<Vec<ActionRow>, String> {
        let v = self
            .request(json!({ "op": "actions", "limit": limit }))
            .await?;
        serde_json::from_value(v["actions"].clone()).map_err(|e| e.to_string())
    }

    pub async fn routines(&mut self) -> Result<RoutineList, String> {
        let v = self.request(json!({ "op": "routines" })).await?;
        serde_json::from_value(v["list"].clone()).map_err(|e| e.to_string())
    }

    /// Runs a routine ("run") or switches it ("enable" with `enabled`), through the gate.
    /// Returns what Kyra said.
    pub async fn routine(
        &mut self,
        verb: &str,
        name: &str,
        enabled: bool,
    ) -> Result<String, String> {
        Self::text_result(
            self.request(
                json!({ "op": "routine", "verb": verb, "name": name, "enabled": enabled }),
            )
            .await?,
        )
    }

    /// Read-only information: "battery", "system", "volume", "time", "date".
    pub async fn info(&mut self, what: &str) -> Result<String, String> {
        Self::text_result(self.request(json!({ "op": "info", "what": what })).await?)
    }

    /// Asks the connected UI to show "orb", "bar" or "dashboard". False if no UI is connected.
    pub async fn show_ui(&mut self, what: &str) -> Result<bool, String> {
        Ok(self
            .request(json!({ "op": "show_ui", "what": what }))
            .await?["ok"]
            .as_bool()
            == Some(true))
    }

    pub async fn push_to_talk(&mut self) -> Result<(), String> {
        self.request(json!({ "op": "push_to_talk" }))
            .await
            .map(|_| ())
    }

    /// Turns this connection into an event stream.
    pub async fn subscribe(mut self) -> Result<EventStream, String> {
        let v = self.request(json!({ "op": "subscribe" })).await?;
        if v["ok"].as_bool() != Some(true) {
            return Err(v["text"].as_str().unwrap_or("refused").to_owned());
        }
        Ok(EventStream {
            lines: self.lines,
            _write: self.write,
        })
    }
}

/// Events from the core, one per line.
pub struct EventStream {
    lines: Lines<BufReader<OwnedReadHalf>>,
    _write: OwnedWriteHalf,
}

impl EventStream {
    /// The next event; `None` when Kyra closed the link.
    pub async fn next(&mut self) -> Option<LinkEvent> {
        loop {
            let line = self.lines.next_line().await.ok().flatten()?;
            if let Ok(event) = serde_json::from_str(&line) {
                return Some(event);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_as_tagged_json() {
        let e = LinkEvent::Said { text: "Hi.".into() };
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(s, r#"{"event":"said","text":"Hi."}"#);
        assert_eq!(serde_json::from_str::<LinkEvent>(&s).unwrap(), e);
        assert_eq!(
            serde_json::to_string(&LinkEvent::Quit).unwrap(),
            r#"{"event":"quit"}"#
        );
    }

    #[test]
    fn missing_endpoint_is_none() {
        assert!(read_endpoint(Path::new("/definitely/not/here")).is_none());
    }
}
