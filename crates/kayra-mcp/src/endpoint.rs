//! The loopback bridge between `kayra mcp` processes and the running core.
//!
//! The core listens on 127.0.0.1 on a random port and writes the port and a random token to
//! `%LOCALAPPDATA%\Kayra\core-endpoint.json`. `kayra mcp` reads that file and sends one JSON
//! line per tool call: `{"token": "...", "tool": "open_app", "args": {...}}`. The answer is one
//! line: `{"ok": true, "text": "..."}`. Only processes that can read your own local app data
//! folder can learn the token.

use kayra_core::Core;
use serde_json::{Value, json};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

pub fn endpoint_file(data_dir: &Path) -> PathBuf {
    data_dir.join("core-endpoint.json")
}

/// A hard-to-guess token from the OS-seeded hasher keys and the clock. Not cryptographic:
/// it is defence in depth on top of loopback-only listening and the file living in your own
/// local app data folder. Swap in a CSPRNG if the endpoint is ever exposed further.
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

/// Starts the core's side of the bridge. Returns the address it listens on.
pub async fn serve(core: Arc<Core>, data_dir: &Path) -> std::io::Result<std::net::SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let secret = token();
    std::fs::create_dir_all(data_dir)?;
    let info = json!({ "port": addr.port(), "token": secret, "pid": std::process::id() });
    std::fs::write(endpoint_file(data_dir), info.to_string())?;
    tracing::info!(%addr, "tool endpoint ready");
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
                    tracing::debug!(error = %e, "tool connection ended");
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
        let answer = if request["token"].as_str() != Some(secret) {
            json!({ "ok": false, "text": "Kayra refused the connection: wrong token." })
        } else {
            let tool = request["tool"].as_str().unwrap_or("").to_owned();
            let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
            match core.call_tool(&tool, &args).await {
                Ok(text) => json!({ "ok": true, "text": text }),
                Err(text) => json!({ "ok": false, "text": text }),
            }
        };
        let mut out = answer.to_string();
        out.push('\n');
        write.write_all(out.as_bytes()).await?;
    }
    Ok(())
}

/// The `kayra mcp` side: a connection to the running core.
pub struct CoreClient {
    lines: tokio::io::Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
    write: tokio::net::tcp::OwnedWriteHalf,
    token: String,
}

impl CoreClient {
    /// Connects if Kayra is running; `None` otherwise.
    pub async fn connect(data_dir: &Path) -> Option<Self> {
        let info: Value =
            serde_json::from_str(&std::fs::read_to_string(endpoint_file(data_dir)).ok()?).ok()?;
        let port = u16::try_from(info["port"].as_u64()?).ok()?;
        let token = info["token"].as_str()?.to_owned();
        let stream = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let (read, write) = stream.into_split();
        Some(Self {
            lines: BufReader::new(read).lines(),
            write,
            token,
        })
    }

    pub async fn call(&mut self, tool: &str, args: &Value) -> Result<String, String> {
        let mut line = json!({ "token": self.token, "tool": tool, "args": args }).to_string();
        line.push('\n');
        self.write
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "Kayra stopped while I was asking it.".to_owned())?;
        let answer = self
            .lines
            .next_line()
            .await
            .ok()
            .flatten()
            .ok_or_else(|| "Kayra stopped before answering.".to_owned())?;
        let v: Value = serde_json::from_str(&answer)
            .map_err(|_| "Kayra sent an answer I couldn't read.".to_owned())?;
        let text = v["text"].as_str().unwrap_or("").to_owned();
        if v["ok"].as_bool() == Some(true) {
            Ok(text)
        } else {
            Err(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kayra_core::{Catalogue, Config};

    #[tokio::test]
    async fn round_trip_through_the_core() {
        let dir = std::env::temp_dir().join(format!("kayra-endpoint-{}", std::process::id()));
        let hands = Arc::new(kayra_hands::FakeHands::new());
        let core = Arc::new(Core::new(
            &Config::default(),
            &Catalogue::built_in(),
            hands.clone(),
            Arc::new(kayra_brain::NoBrain),
            kayra_store::Store::in_memory().unwrap(),
        ));
        serve(core, &dir).await.unwrap();
        let mut client = CoreClient::connect(&dir).await.expect("connect");
        let text = client
            .call("open_app", &json!({ "name": "notepad" }))
            .await
            .unwrap();
        assert_eq!(text, "Opening notepad.");
        assert!(
            client
                .call("power", &json!({ "command": "shutdown" }))
                .await
                .unwrap()
                .starts_with("Not done yet")
        );
        assert_eq!(hands.entries().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn wrong_token_is_refused() {
        let dir = std::env::temp_dir().join(format!("kayra-endpoint-bad-{}", std::process::id()));
        let core = Arc::new(Core::new(
            &Config::default(),
            &Catalogue::built_in(),
            Arc::new(kayra_hands::FakeHands::new()),
            Arc::new(kayra_brain::NoBrain),
            kayra_store::Store::in_memory().unwrap(),
        ));
        serve(core, &dir).await.unwrap();
        let mut client = CoreClient::connect(&dir).await.unwrap();
        client.token = "wrong".into();
        assert!(
            client
                .call("open_app", &json!({ "name": "notepad" }))
                .await
                .unwrap_err()
                .contains("wrong token")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
