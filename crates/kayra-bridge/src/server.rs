//! The WebSocket server and the request/reply correlation.

use crate::BridgeSettings;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;

/// Why a command did not produce a result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BridgeError {
    #[error("Chrome isn't connected to Kayra")]
    NotConnected,
    #[error("Chrome didn't answer in time")]
    Timeout,
    #[error("Chrome disconnected before answering")]
    Disconnected,
    /// The extension ran the command and reported an error (its own words).
    #[error("{0}")]
    Extension(String),
}

type Reply = Result<Value, String>;

struct Conn {
    generation: u64,
    tx: mpsc::UnboundedSender<String>,
    version: Option<String>,
}

struct Inner {
    conn: Mutex<Option<Conn>>,
    /// Request id -> (connection generation, where the reply goes).
    pending: Mutex<HashMap<u64, (u64, oneshot::Sender<Reply>)>>,
    next_id: AtomicU64,
    next_generation: AtomicU64,
    timeout: Duration,
    port: Mutex<Option<u16>>,
}

/// A handle to the bridge. Cheap to clone; every clone talks to the same extension.
#[derive(Clone)]
pub struct Bridge {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for Bridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bridge")
            .field("port", &self.port())
            .field("connected", &self.connected())
            .finish()
    }
}

impl Bridge {
    /// A bridge that is not listening yet. Use [`Bridge::start`] for the real server, or
    /// [`Bridge::loopback`] in tests.
    pub fn new(timeout: Duration) -> Self {
        Self {
            inner: Arc::new(Inner {
                conn: Mutex::new(None),
                pending: Mutex::new(HashMap::new()),
                next_id: AtomicU64::new(1),
                next_generation: AtomicU64::new(1),
                timeout,
                port: Mutex::new(None),
            }),
        }
    }

    /// Binds 127.0.0.1:`settings.port` (0 picks a free port, for tests) and accepts the
    /// extension in the background. Fails if the port is taken, which usually means another
    /// Kayra is already running.
    pub async fn start(settings: &BridgeSettings) -> std::io::Result<Self> {
        let bridge = Self::new(Duration::from_secs(settings.timeout_seconds.max(1)));
        let listener = TcpListener::bind(("127.0.0.1", settings.port)).await?;
        *bridge.inner.port.lock().expect("bridge") = Some(listener.local_addr()?.port());
        let origins = Arc::new(settings.allowed_origins());
        let accept = bridge.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    continue;
                };
                tokio::spawn(serve(accept.clone(), stream, origins.clone()));
            }
        });
        Ok(bridge)
    }

    /// The port the server listens on, once started.
    pub fn port(&self) -> Option<u16> {
        *self.inner.port.lock().expect("bridge")
    }

    pub fn connected(&self) -> bool {
        self.inner.conn.lock().expect("bridge").is_some()
    }

    /// The extension's version from its hello, while connected.
    pub fn version(&self) -> Option<String> {
        self.inner
            .conn
            .lock()
            .expect("bridge")
            .as_ref()
            .and_then(|c| c.version.clone())
    }

    /// Sends one command to the extension and waits for its answer.
    pub async fn call(&self, cmd: &str, args: Value) -> Result<Value, BridgeError> {
        self.call_with_timeout(cmd, args, self.inner.timeout).await
    }

    pub async fn call_with_timeout(
        &self,
        cmd: &str,
        args: Value,
        timeout: Duration,
    ) -> Result<Value, BridgeError> {
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (reply_tx, reply_rx) = oneshot::channel();
        {
            let conn = self.inner.conn.lock().expect("bridge");
            let Some(conn) = conn.as_ref() else {
                return Err(BridgeError::NotConnected);
            };
            self.inner
                .pending
                .lock()
                .expect("bridge")
                .insert(id, (conn.generation, reply_tx));
            let frame = json!({ "id": id, "cmd": cmd, "args": args }).to_string();
            if conn.tx.send(frame).is_err() {
                self.inner.pending.lock().expect("bridge").remove(&id);
                return Err(BridgeError::Disconnected);
            }
        }
        let answer = tokio::time::timeout(timeout, reply_rx).await;
        self.inner.pending.lock().expect("bridge").remove(&id);
        match answer {
            Err(_) => Err(BridgeError::Timeout),
            Ok(Err(_)) => Err(BridgeError::Disconnected),
            Ok(Ok(Ok(value))) => Ok(value),
            Ok(Ok(Err(error))) => Err(BridgeError::Extension(error)),
        }
    }

    /// Makes `tx` the extension connection. An older connection is dropped (its writer sees
    /// the channel close and closes the socket).
    fn attach(&self, tx: mpsc::UnboundedSender<String>) -> u64 {
        let generation = self.inner.next_generation.fetch_add(1, Ordering::Relaxed);
        *self.inner.conn.lock().expect("bridge") = Some(Conn {
            generation,
            tx,
            version: None,
        });
        generation
    }

    /// A connection ended. Requests that were waiting on it fail at once.
    fn detach(&self, generation: u64) {
        {
            let mut conn = self.inner.conn.lock().expect("bridge");
            if conn.as_ref().is_some_and(|c| c.generation == generation) {
                *conn = None;
            }
        }
        self.inner
            .pending
            .lock()
            .expect("bridge")
            .retain(|_, (g, _)| *g != generation);
    }

    fn on_text(&self, generation: u64, text: &str) {
        let Ok(msg) = serde_json::from_str::<Value>(text) else {
            return;
        };
        match msg.get("type").and_then(Value::as_str) {
            Some("hello") => {
                let version = msg
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                tracing::info!(version = ?version, "Kayra Bridge extension connected");
                if let Some(conn) = self.inner.conn.lock().expect("bridge").as_mut()
                    && conn.generation == generation
                {
                    conn.version = version;
                }
                return;
            }
            Some("ping") => return, // keeps the extension's service worker alive; no answer
            _ => {}
        }
        let Some(id) = msg.get("id").and_then(Value::as_u64) else {
            return;
        };
        let slot = self.inner.pending.lock().expect("bridge").remove(&id);
        let Some((g, reply_tx)) = slot else {
            return; // late answer to a request that already timed out
        };
        if g != generation {
            return;
        }
        let reply = if msg.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(msg.get("result").cloned().unwrap_or(Value::Null))
        } else {
            Err(msg
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("the command failed")
                .to_owned())
        };
        let _ = reply_tx.send(reply);
    }

    /// Connects an in-memory stand-in for the extension, for tests of code that uses the
    /// bridge. The stand-in replaces any real connection.
    pub fn loopback(&self) -> Loopback {
        let (tx, rx) = mpsc::unbounded_channel();
        let generation = self.attach(tx);
        Loopback {
            bridge: self.clone(),
            rx,
            generation,
        }
    }
}

/// One command as the stand-in extension receives it.
#[derive(Debug, Clone, PartialEq)]
pub struct LoopbackRequest {
    pub id: u64,
    pub cmd: String,
    pub args: Value,
}

/// An in-memory extension. Read commands with [`Loopback::next`], answer with
/// [`Loopback::reply`].
pub struct Loopback {
    bridge: Bridge,
    rx: mpsc::UnboundedReceiver<String>,
    generation: u64,
}

impl Loopback {
    pub fn hello(&self, version: &str) {
        self.bridge.on_text(
            self.generation,
            &json!({ "type": "hello", "version": version }).to_string(),
        );
    }

    pub async fn next(&mut self) -> Option<LoopbackRequest> {
        let frame = self.rx.recv().await?;
        let v: Value = serde_json::from_str(&frame).ok()?;
        Some(LoopbackRequest {
            id: v["id"].as_u64()?,
            cmd: v["cmd"].as_str()?.to_owned(),
            args: v["args"].clone(),
        })
    }

    pub fn reply(&self, id: u64, result: Result<Value, String>) {
        let frame = match result {
            Ok(value) => json!({ "id": id, "ok": true, "result": value }),
            Err(error) => json!({ "id": id, "ok": false, "error": error }),
        };
        self.bridge.on_text(self.generation, &frame.to_string());
    }

    /// Answers every command with `respond` until the bridge drops this stand-in.
    pub fn serve<F>(mut self, respond: F) -> tokio::task::JoinHandle<()>
    where
        F: Fn(&str, &Value) -> Result<Value, String> + Send + 'static,
    {
        tokio::spawn(async move {
            while let Some(req) = self.next().await {
                let answer = respond(&req.cmd, &req.args);
                self.reply(req.id, answer);
            }
        })
    }

    pub fn disconnect(self) {
        self.bridge.detach(self.generation);
    }
}

/// One TCP connection: the handshake (with the Origin check), then frames until it closes.
async fn serve(bridge: Bridge, stream: TcpStream, origins: Arc<Vec<String>>) {
    let check = move |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let origin = req
            .headers()
            .get("origin")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if req.uri().path() == "/kayra" && origins.iter().any(|o| o == origin) {
            Ok(resp)
        } else {
            tracing::warn!(origin, path = req.uri().path(), "bridge connection refused");
            let mut refusal = ErrorResponse::new(Some("forbidden".into()));
            *refusal.status_mut() = StatusCode::FORBIDDEN;
            Err(refusal)
        }
    };
    let handshake = tokio::time::timeout(
        Duration::from_secs(5),
        tokio_tungstenite::accept_hdr_async(stream, check),
    )
    .await;
    let Ok(Ok(ws)) = handshake else {
        return;
    };
    let (mut sink, mut frames) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let generation = bridge.attach(tx);
    let writer = tokio::spawn(async move {
        while let Some(text) = rx.recv().await {
            if sink.send(Message::text(text)).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    while let Some(Ok(msg)) = frames.next().await {
        match msg {
            Message::Text(text) => bridge.on_text(generation, text.as_str()),
            Message::Close(_) => break,
            _ => {}
        }
    }
    bridge.detach(generation);
    writer.abort();
    tracing::info!("Kayra Bridge extension disconnected");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;

    async fn started() -> Bridge {
        Bridge::start(&BridgeSettings {
            port: 0,
            timeout_seconds: 2,
            ..Default::default()
        })
        .await
        .unwrap()
    }

    fn request(
        port: u16,
        origin: &str,
    ) -> tokio_tungstenite::tungstenite::handshake::client::Request {
        let mut req = format!("ws://127.0.0.1:{port}/kayra")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert("origin", origin.parse().unwrap());
        req
    }

    async fn wait_until(f: impl Fn() -> bool) {
        for _ in 0..200 {
            if f() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("condition never became true");
    }

    #[tokio::test]
    async fn refuses_web_pages_and_other_extensions() {
        let bridge = started().await;
        let port = bridge.port().unwrap();
        for origin in [
            "https://evil.example",
            "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "null",
        ] {
            let result = tokio_tungstenite::connect_async(request(port, origin)).await;
            assert!(result.is_err(), "{origin} was accepted");
        }
        // Right origin, wrong path.
        let mut req = format!("ws://127.0.0.1:{port}/other")
            .into_client_request()
            .unwrap();
        req.headers_mut().insert(
            "origin",
            "chrome-extension://gdllbbphfpgfcgmpjjklkkkpebimeeel"
                .parse()
                .unwrap(),
        );
        assert!(tokio_tungstenite::connect_async(req).await.is_err());
        assert!(!bridge.connected());
    }

    #[tokio::test]
    async fn real_socket_round_trip() {
        let bridge = started().await;
        let port = bridge.port().unwrap();
        let (ws, _) = tokio_tungstenite::connect_async(request(
            port,
            "chrome-extension://gdllbbphfpgfcgmpjjklkkkpebimeeel",
        ))
        .await
        .unwrap();
        let (mut sink, mut frames) = ws.split();
        sink.send(Message::text(r#"{"type":"hello","version":"1.16.1"}"#))
            .await
            .unwrap();
        wait_until(|| bridge.version().as_deref() == Some("1.16.1")).await;

        // A fake extension: answers tabs.list, fails anything else.
        tokio::spawn(async move {
            while let Some(Ok(Message::Text(t))) = frames.next().await {
                let v: Value = serde_json::from_str(t.as_str()).unwrap();
                let answer = if v["cmd"] == "tabs.list" {
                    json!({ "id": v["id"], "ok": true, "result": [{ "id": 1, "title": "Inbox" }] })
                } else {
                    json!({ "id": v["id"], "ok": false, "error": "unknown command" })
                };
                sink.send(Message::text(answer.to_string())).await.unwrap();
            }
        });

        let tabs = bridge.call("tabs.list", json!({})).await.unwrap();
        assert_eq!(tabs[0]["title"], "Inbox");
        assert_eq!(
            bridge.call("nope", json!({})).await,
            Err(BridgeError::Extension("unknown command".into()))
        );
    }

    #[tokio::test]
    async fn not_connected_timeout_and_disconnect() {
        let bridge = Bridge::new(Duration::from_millis(50));
        assert_eq!(
            bridge.call("tabs.list", json!({})).await,
            Err(BridgeError::NotConnected)
        );

        let mut ext = bridge.loopback();
        ext.hello("1.16.1");
        assert!(bridge.connected());
        assert_eq!(
            bridge.call("tabs.list", json!({})).await,
            Err(BridgeError::Timeout)
        );
        assert_eq!(ext.next().await.unwrap().cmd, "tabs.list");

        let waiting = {
            let b = bridge.clone();
            tokio::spawn(async move {
                b.call_with_timeout("page.text", json!({}), Duration::from_secs(5))
                    .await
            })
        };
        let req = ext.next().await.unwrap();
        assert_eq!(req.cmd, "page.text");
        ext.disconnect();
        assert_eq!(waiting.await.unwrap(), Err(BridgeError::Disconnected));
        assert!(!bridge.connected());
    }

    #[tokio::test]
    async fn a_new_connection_replaces_the_old_one() {
        let bridge = Bridge::new(Duration::from_secs(1));
        let old = bridge.loopback();
        old.hello("1.0.0");
        let new = bridge.loopback();
        new.hello("1.16.1");
        assert_eq!(bridge.version().as_deref(), Some("1.16.1"));
        // The old one going away doesn't disconnect the new one.
        old.disconnect();
        assert!(bridge.connected());
        new.serve(|_, _| Ok(json!("pong")));
        assert_eq!(bridge.call("ping", json!({})).await, Ok(json!("pong")));
    }
}
