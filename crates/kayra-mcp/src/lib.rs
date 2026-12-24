//! Kayra as an MCP server.
//!
//! Claude Code (Kayra's brain, or your own Claude Code / Claude Desktop) starts
//! `kayra.exe mcp`, which speaks the Model Context Protocol over stdio: newline-delimited
//! JSON-RPC 2.0 with `initialize`, `tools/list` and `tools/call`. Tool calls are forwarded
//! to the running Kayra core over a local loopback connection ([`endpoint`]), so they hit the
//! same safety gate, the same "should I go ahead?" and the same undo log as typed commands.
//! If Kayra isn't running, `kayra mcp` hosts a core of its own; confirm-level actions then
//! can't be approved and say so.
//!
//! Hand-written instead of using an SDK: the three methods Kayra needs are ~150 lines, and
//! this keeps the binary small and the protocol visible.

pub mod endpoint;

use serde_json::{Value, json};
use std::future::Future;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// MCP protocol revision Kayra implements. A client asking for another one gets this one
/// back, which the spec allows; the three methods used here are the same in every revision.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

const INSTRUCTIONS: &str = "Kayra controls the user's Windows PC. Every tool call is checked by Kayra's safety rules. \
If a result says the user must confirm, tell the user you asked and wait; never retry the call.";

/// The tool list in MCP's shape, straight from the core's catalogue.
pub fn tools_list() -> Value {
    let tools: Vec<Value> = kayra_core::tools::catalogue()
        .into_iter()
        .map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.schema }))
        .collect();
    json!({ "tools": tools })
}

fn reply(id: &Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// Handles one JSON-RPC message. Returns the response, or `None` for notifications.
/// `call` runs a tool and returns its text, or an error text for the brain.
pub async fn handle_message<F, Fut>(message: &Value, call: &F) -> Option<Value>
where
    F: Fn(String, Value) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let id = message.get("id")?.clone(); // no id: a notification, nothing to answer
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    Some(match method {
        "initialize" => reply(
            &id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "kayra", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }),
        ),
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, tools_list()),
        "tools/call" => {
            let params = message.get("params").cloned().unwrap_or(Value::Null);
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return Some(error(&id, -32602, "tools/call needs a tool name"));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let (text, is_error) = match call(name.to_owned(), args).await {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            reply(
                &id,
                json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }),
            )
        }
        _ => error(&id, -32601, &format!("method not found: {method}")),
    })
}

/// Serves MCP on stdin/stdout until stdin closes. Logs go to the log file, never stdout,
/// because stdout belongs to the protocol.
pub async fn serve_stdio<F, Fut>(call: F) -> std::io::Result<()>
where
    F: Fn(String, Value) -> Fut,
    Fut: Future<Output = Result<String, String>>,
{
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle_message(&message, &call).await,
            Err(_) => Some(error(&Value::Null, -32700, "parse error")),
        };
        if let Some(response) = response {
            let mut text = response.to_string();
            text.push('\n');
            out.write_all(text.as_bytes()).await?;
            out.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fake_call(name: String, _args: Value) -> Result<String, String> {
        if name == "open_app" {
            Ok("Opening calculator.".into())
        } else {
            Err("no such tool".into())
        }
    }

    #[tokio::test]
    async fn initialize_and_list() {
        let init = handle_message(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}), &fake_call)
            .await
            .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "kayra");
        let list = handle_message(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
            &fake_call,
        )
        .await
        .unwrap();
        let names: Vec<&str> = list["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"open_app") && names.contains(&"power"));
    }

    #[tokio::test]
    async fn calls_and_errors() {
        let ok = handle_message(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"open_app","arguments":{"name":"calculator"}}}), &fake_call)
            .await
            .unwrap();
        assert_eq!(ok["result"]["content"][0]["text"], "Opening calculator.");
        assert_eq!(ok["result"]["isError"], false);
        let bad = handle_message(
            &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"nope"}}),
            &fake_call,
        )
        .await
        .unwrap();
        assert_eq!(bad["result"]["isError"], true);
        let unknown = handle_message(
            &json!({"jsonrpc":"2.0","id":5,"method":"resources/list"}),
            &fake_call,
        )
        .await
        .unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        assert!(
            handle_message(
                &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                &fake_call
            )
            .await
            .is_none()
        );
    }
}
