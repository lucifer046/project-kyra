//! The core's side of the local link (protocol in `kyra-link`). The UI and `kyra mcp`
//! connect here; tool calls and typed commands go through the same pipeline and safety gate
//! as everything else.

use crate::{Core, Event};
use kyra_link::{
    ActionRow, EndpointInfo, LinkEvent, RoutineList, RoutineRow, Status, endpoint_file,
};
use serde_json::{Value, json};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

/// A hard-to-guess token from the OS-seeded hasher keys and the clock. Not cryptographic:
/// defence in depth on top of loopback-only listening and the file living in your own local
/// app data folder. Swap in a CSPRNG if the endpoint is ever exposed further.
fn token() -> String {
    let mut out = String::new();
    for _ in 0..2 {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// Core events as the link streams them. Internal-only events return None.
pub fn to_link_event(event: &Event) -> Option<LinkEvent> {
    Some(match event {
        Event::State(s) => LinkEvent::State {
            state: s.as_str().to_owned(),
        },
        Event::Heard(t) => LinkEvent::Heard { text: t.clone() },
        Event::Said(t) => LinkEvent::Said { text: t.clone() },
        Event::Action { key, risk, outcome } => LinkEvent::Action {
            key: key.clone(),
            risk: risk.clone(),
            outcome: outcome.clone(),
        },
        Event::MicrophoneOpen(open) => LinkEvent::Microphone { open: *open },
        Event::TimerFinished(label) => LinkEvent::Timer {
            label: label.clone(),
        },
        Event::ShowUi(what) => LinkEvent::ShowUi { what: what.clone() },
        Event::Quit => LinkEvent::Quit,
        Event::StopSpeaking | Event::PushToTalk => return None,
    })
}

/// Starts the link server and writes the endpoint file. Returns the address.
pub async fn serve(core: Arc<Core>, data_dir: &Path) -> std::io::Result<std::net::SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let secret = token();
    std::fs::create_dir_all(data_dir)?;
    let info = EndpointInfo {
        port: addr.port(),
        token: secret.clone(),
        pid: std::process::id(),
    };
    std::fs::write(
        endpoint_file(data_dir),
        serde_json::to_string(&info).map_err(std::io::Error::other)?,
    )?;
    tracing::info!(%addr, "link ready");
    tokio::spawn(async move {
        loop {
            let Ok((stream, peer)) = listener.accept().await else {
                continue;
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let core = core.clone();
            let secret = secret.clone();
            tokio::spawn(async move {
                if let Err(e) = handle_connection(stream, core, &secret).await {
                    tracing::debug!(error = %e, "link connection ended");
                }
            });
        }
    });
    Ok(addr)
}

async fn handle_connection(
    stream: TcpStream,
    core: Arc<Core>,
    secret: &str,
) -> std::io::Result<()> {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    while let Some(line) = lines.next_line().await? {
        let request: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if request["token"].as_str() != Some(secret) {
            write
                .write_all(
                    b"{\"ok\":false,\"text\":\"Kyra refused the connection: wrong token.\"}\n",
                )
                .await?;
            continue;
        }
        let op = request["op"].as_str().unwrap_or("");
        let answer = match op {
            "tool" => {
                let tool = request["tool"].as_str().unwrap_or("").to_owned();
                let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
                match core.call_tool(&tool, &args).await {
                    Ok(text) => json!({ "ok": true, "text": text }),
                    Err(text) => json!({ "ok": false, "text": text }),
                }
            }
            "command" => {
                let text = request["text"].as_str().unwrap_or("");
                let reply = core.handle(text, crate::Source::Typed).await;
                json!({ "ok": true, "say": reply.say, "spoke": reply.spoke })
            }
            "status" => {
                // Reads the registry or asks Windows, so not on the async thread.
                let c = core.clone();
                let status = tokio::task::spawn_blocking(move || c.status())
                    .await
                    .unwrap_or_default();
                json!({ "ok": true, "status": status })
            }
            "routines" => json!({ "ok": true, "list": core.routine_list() }),
            "routine" => {
                let verb = request["verb"].as_str().unwrap_or("");
                let name = request["name"].as_str().unwrap_or("");
                if !matches!(verb, "run" | "enable") || name.is_empty() {
                    json!({ "ok": false, "text": "unknown routine request" })
                } else {
                    let mut action = kyra_policy::Action::new("routine", verb).target(name);
                    if verb == "enable" {
                        let on = request["enabled"].as_bool().unwrap_or(true);
                        action = action.param("enabled", on.to_string());
                    }
                    let text = core.gate_from(action, "ui").await;
                    core.announce(&text);
                    json!({ "ok": true, "text": text })
                }
            }
            "actions" => {
                let limit = request["limit"].as_u64().unwrap_or(50).min(500) as u32;
                let rows: Vec<ActionRow> = core
                    .recent_actions(limit)
                    .into_iter()
                    .map(|r| ActionRow {
                        at_unix: r.at_unix,
                        source: r.source,
                        action: r.action,
                        risk: r.risk,
                        reason: r.reason,
                        outcome: r.outcome,
                        message: r.message,
                    })
                    .collect();
                json!({ "ok": true, "actions": rows })
            }
            "info" => {
                let what = request["what"].as_str().unwrap_or("");
                match core.read_info(what).await {
                    Some(text) => json!({ "ok": true, "text": text }),
                    None => json!({ "ok": false, "text": format!("no such info '{what}'") }),
                }
            }
            "show_ui" => {
                let what = request["what"].as_str().unwrap_or("dashboard");
                json!({ "ok": core.show_ui(what) })
            }
            "push_to_talk" => {
                core.push_to_talk();
                json!({ "ok": true })
            }
            "subscribe" => {
                write.write_all(b"{\"ok\":true}\n").await?;
                return stream_events(core, write).await;
            }
            other => json!({ "ok": false, "text": format!("unknown op '{other}'") }),
        };
        let mut out = answer.to_string();
        out.push('\n');
        write.write_all(out.as_bytes()).await?;
    }
    Ok(())
}

async fn stream_events(
    core: Arc<Core>,
    mut write: tokio::net::tcp::OwnedWriteHalf,
) -> std::io::Result<()> {
    let mut events = core.subscribe();
    core.ui_subscribers.fetch_add(1, Ordering::SeqCst);
    let result = async {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Some(link) = to_link_event(&event) {
                        let mut line =
                            serde_json::to_string(&link).map_err(std::io::Error::other)?;
                        line.push('\n');
                        write.write_all(line.as_bytes()).await?;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return Ok(()),
            }
        }
    }
    .await;
    core.ui_subscribers.fetch_sub(1, Ordering::SeqCst);
    result
}

impl Core {
    /// The Routines screen's list.
    pub fn routine_list(&self) -> RoutineList {
        let store = self.routines.lock().expect("routines");
        RoutineList {
            routines: store
                .list()
                .iter()
                .map(|r| RoutineRow {
                    name: r.name.clone(),
                    description: r.describe(),
                    enabled: r.enabled,
                    once: r.once,
                })
                .collect(),
            error: store.error().map(str::to_owned),
            path: store.path().map(|p| p.display().to_string()),
        }
    }

    pub fn status(&self) -> Status {
        Status {
            state: self.state().as_str().to_owned(),
            listening: self.listening(),
            brain: self.brain.name().to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            starts_with_windows: self.hands.starts_with_windows(),
        }
    }

    /// Asks a connected UI to show a surface ("orb", "bar", "dashboard"). Returns false when
    /// no UI is connected, so the caller can start one.
    pub fn show_ui(&self, what: &str) -> bool {
        if self.ui_subscribers.load(Ordering::SeqCst) == 0 {
            return false;
        }
        self.emit(Event::ShowUi(what.to_owned()));
        true
    }

    /// Read-only information for the dashboard (battery, system, volume, time, date). Not
    /// audited: it changes nothing and the dashboard asks for it every 30 seconds.
    pub async fn read_info(&self, what: &str) -> Option<String> {
        let action = match what {
            "battery" | "system" | "volume" => kyra_policy::Action::new("info", what),
            "time" => return Some(chrono::Local::now().format("%-I:%M %p").to_string()),
            "date" => return Some(chrono::Local::now().format("%A, %-d %B %Y").to_string()),
            _ => return None,
        };
        let hands = self.hands.clone();
        tokio::task::spawn_blocking(move || hands.execute(&action).result.message)
            .await
            .ok()
    }

    /// Push-to-talk from the orb or another process; the voice module listens for it.
    pub fn push_to_talk(&self) {
        self.emit(Event::StopSpeaking);
        self.emit(Event::PushToTalk);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalogue, Config};
    use kyra_link::CoreClient;

    fn core() -> (Arc<Core>, Arc<kyra_hands::FakeHands>) {
        let hands = Arc::new(kyra_hands::FakeHands::new());
        let core = Arc::new(Core::new(
            &Config::default(),
            &Catalogue::built_in(),
            hands.clone(),
            Arc::new(kyra_brain::NoBrain),
            kyra_store::Store::in_memory().unwrap(),
        ));
        (core, hands)
    }

    #[tokio::test]
    async fn routines_page_ops() {
        let (core, hands) = core();
        let d = dir("routines");
        serve(core.clone(), &d).await.unwrap();
        let mut c = CoreClient::connect(&d).await.expect("connect");
        assert!(c.routines().await.unwrap().routines.is_empty());
        c.call_tool(
            "create_routine",
            &json!({
                "name": "Quiet",
                "trigger": { "kind": "time", "at": "22:00" },
                "steps": [{ "kind": "action", "tool": "set_mute", "args": { "muted": true } }]
            }),
        )
        .await
        .unwrap();
        let list = c.routines().await.unwrap();
        assert_eq!(
            list.routines[0].description,
            "every day at 22:00: set mute true"
        );
        c.routine("enable", "Quiet", false).await.unwrap();
        assert!(!c.routines().await.unwrap().routines[0].enabled);
        c.routine("run", "quiet", true).await.unwrap();
        assert_eq!(hands.entries(), vec!["media.mute".to_owned()]);
        assert!(
            c.routine("delete", "Quiet", true).await.is_err(),
            "the page can't delete"
        );
    }

    fn dir(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("kyra-link-{name}-{}", std::process::id()))
    }

    #[tokio::test]
    async fn tools_commands_status_and_actions() {
        let (core, hands) = core();
        let d = dir("ops");
        serve(core, &d).await.unwrap();
        let mut c = CoreClient::connect(&d).await.expect("connect");
        assert_eq!(
            c.call_tool("open_app", &json!({ "name": "notepad" }))
                .await
                .unwrap(),
            "Opening notepad."
        );
        assert!(
            c.call_tool("power", &json!({ "command": "shutdown" }))
                .await
                .unwrap()
                .starts_with(crate::NEEDS_CONFIRMATION)
        );
        assert_eq!(hands.entries().len(), 1);
        assert_eq!(
            c.command("set volume to 30%").await.unwrap(),
            "Volume set to 30 percent."
        );
        assert_eq!(c.status().await.unwrap().state, "idle");
        assert!(!c.actions(10).await.unwrap().is_empty());
        let before = c.actions(100).await.unwrap().len();
        assert!(
            c.request(json!({ "op": "info", "what": "battery" }))
                .await
                .unwrap()["ok"]
                .as_bool()
                .unwrap()
        );
        assert_eq!(
            c.actions(100).await.unwrap().len(),
            before,
            "info reads are not audited"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[tokio::test]
    async fn subscribers_get_events_and_show_ui_works() {
        let (core, _) = core();
        let d = dir("sub");
        serve(core.clone(), &d).await.unwrap();
        assert!(!core.show_ui("bar"), "no UI connected yet");
        let mut stream = CoreClient::connect(&d)
            .await
            .unwrap()
            .subscribe()
            .await
            .unwrap();
        // Wait until the server registered the subscriber.
        for _ in 0..50 {
            if core.ui_subscribers.load(Ordering::SeqCst) > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(core.show_ui("bar"));
        assert_eq!(
            stream.next().await,
            Some(LinkEvent::ShowUi { what: "bar".into() })
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[tokio::test]
    async fn wrong_token_is_refused() {
        let (core, _) = core();
        let d = dir("token");
        serve(core, &d).await.unwrap();
        let info = kyra_link::read_endpoint(&d).unwrap();
        let stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let (read, mut write) = stream.into_split();
        write
            .write_all(b"{\"token\":\"wrong\",\"op\":\"status\"}\n")
            .await
            .unwrap();
        let answer = BufReader::new(read)
            .lines()
            .next_line()
            .await
            .unwrap()
            .unwrap();
        assert!(answer.contains("wrong token"));
        let _ = std::fs::remove_dir_all(d);
    }
}
