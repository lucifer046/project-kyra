//! Kayra's tool catalogue: the actions the brain (Claude) may ask for.
//!
//! This is the "let the AI decide" half of Kayra. The local router only handles fast, safe
//! basics; for everything else Claude reads these descriptions, decides which tools to call
//! and with what arguments, and Kayra runs them. Every call becomes an [`Action`] and goes
//! through the same safety gate as a typed command, so Claude can ask for a shutdown but
//! cannot skip the "should I go ahead?".
//!
//! To add a capability: add a [`ToolSpec`] here, map it to an action in [`to_action`], and
//! handle the action in `kayra-hands` (or in the core for timers and time). The MCP server
//! (`kayra mcp`) lists whatever is in [`catalogue`], so nothing else needs to change.

use kayra_policy::Action;
use serde_json::{Value, json};

/// One tool as the brain sees it.
#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    /// JSON Schema for the arguments.
    pub schema: Value,
}

/// What a tool call turns into.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolCall {
    Action(Action),
    Undo,
}

fn obj(props: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": props, "required": required, "additionalProperties": false })
}

/// Every tool Kayra offers the brain.
pub fn catalogue() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "open_app",
            description: "Open an app on the user's Windows PC by its everyday name (\"notepad\", \"vs code\", \"spotify\"). Kayra finds it in its catalogue or the Start menu.",
            schema: obj(
                json!({ "name": { "type": "string", "description": "App name as the user would say it" } }),
                &["name"],
            ),
        },
        ToolSpec {
            name: "close_app",
            description: "Close an app's windows, like clicking X, so unsaved work still prompts.",
            schema: obj(json!({ "name": { "type": "string" } }), &["name"]),
        },
        ToolSpec {
            name: "open_website",
            description: "Open a web address in the user's default browser. For a search, build a search URL (for example https://www.google.com/search?q=...).",
            schema: obj(
                json!({ "url": { "type": "string", "description": "Full https:// address" } }),
                &["url"],
            ),
        },
        ToolSpec {
            name: "set_volume",
            description: "Set the master volume to a level from 0 to 100.",
            schema: obj(
                json!({ "level": { "type": "integer", "minimum": 0, "maximum": 100 } }),
                &["level"],
            ),
        },
        ToolSpec {
            name: "change_volume",
            description: "Raise or lower the master volume by a number of points (negative lowers).",
            schema: obj(
                json!({ "delta": { "type": "integer", "minimum": -100, "maximum": 100 } }),
                &["delta"],
            ),
        },
        ToolSpec {
            name: "set_mute",
            description: "Mute or unmute the sound.",
            schema: obj(json!({ "muted": { "type": "boolean" } }), &["muted"]),
        },
        ToolSpec {
            name: "set_brightness",
            description: "Set screen brightness from 0 to 100. Very low levels ask the user first.",
            schema: obj(
                json!({ "level": { "type": "integer", "minimum": 0, "maximum": 100 } }),
                &["level"],
            ),
        },
        ToolSpec {
            name: "change_brightness",
            description: "Raise or lower screen brightness by a number of points (negative dims).",
            schema: obj(
                json!({ "delta": { "type": "integer", "minimum": -100, "maximum": 100 } }),
                &["delta"],
            ),
        },
        ToolSpec {
            name: "window",
            description: "Act on the window the user is working in: snap it left or right, minimise, maximise, restore or close it, or show the desktop.",
            schema: obj(
                json!({ "command": { "type": "string", "enum": ["snap_left", "snap_right", "minimize", "maximize", "restore", "close", "show_desktop"] } }),
                &["command"],
            ),
        },
        ToolSpec {
            name: "take_screenshot",
            description: "Save a screenshot of all screens to the user's Pictures\\Screenshots folder. It is not sent anywhere.",
            schema: obj(json!({}), &[]),
        },
        ToolSpec {
            name: "media",
            description: "Press a media key: play or pause, next track, previous track.",
            schema: obj(
                json!({ "command": { "type": "string", "enum": ["play_pause", "next", "previous"] } }),
                &["command"],
            ),
        },
        ToolSpec {
            name: "type_text",
            description: "Type text into whatever has keyboard focus, as if the user typed it.",
            schema: obj(json!({ "text": { "type": "string" } }), &["text"]),
        },
        ToolSpec {
            name: "press_keys",
            description: "Press a key combination such as \"ctrl+c\", \"ctrl+v\", \"alt+f4\", \"win+d\" or \"enter\".",
            schema: obj(json!({ "keys": { "type": "string" } }), &["keys"]),
        },
        ToolSpec {
            name: "start_timer",
            description: "Start a countdown timer that rings when done.",
            schema: obj(
                json!({ "seconds": { "type": "integer", "minimum": 1, "maximum": 86400 } }),
                &["seconds"],
            ),
        },
        ToolSpec {
            name: "cancel_timer",
            description: "Cancel the timer that would ring soonest.",
            schema: obj(json!({}), &[]),
        },
        ToolSpec {
            name: "get_info",
            description: "Read local information: battery, system (CPU, memory, uptime), time, date, volume or timers.",
            schema: obj(
                json!({ "what": { "type": "string", "enum": ["battery", "system", "time", "date", "volume", "timers"] } }),
                &["what"],
            ),
        },
        ToolSpec {
            name: "power",
            description: "Lock, shut down, restart, sign out or sleep the computer. Everything except lock asks the user to confirm out loud first; tell them you asked and wait.",
            schema: obj(
                json!({ "command": { "type": "string", "enum": ["lock", "shutdown", "restart", "sign_out", "sleep"] } }),
                &["command"],
            ),
        },
        ToolSpec {
            name: "wifi",
            description: "Turn Wi-Fi on or off. Turning it off asks the user first.",
            schema: obj(json!({ "on": { "type": "boolean" } }), &["on"]),
        },
        ToolSpec {
            name: "undo_last",
            description: "Undo Kayra's last reversible action (volume, brightness, window move, closed app, Wi-Fi, a pending shutdown).",
            schema: obj(json!({}), &[]),
        },
    ]
}

fn s<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("missing text argument '{key}'"))
}

fn i(args: &Value, key: &str) -> Result<i64, String> {
    args.get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| format!("missing number argument '{key}'"))
}

fn b(args: &Value, key: &str) -> Result<bool, String> {
    args.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("missing true/false argument '{key}'"))
}

/// Turns a tool call into an action for the safety gate. Errors are sent back to the brain.
pub fn to_action(name: &str, args: &Value) -> Result<ToolCall, String> {
    let action = match name {
        "open_app" => Action::new("app", "open").target(s(args, "name")?.to_lowercase()),
        "close_app" => Action::new("app", "close").target(s(args, "name")?.to_lowercase()),
        "open_website" => {
            let url = s(args, "url")?;
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err("url must start with https://".into());
            }
            Action::new("browser", "open_site")
                .target(url)
                .param("name", "that page")
        }
        "set_volume" => Action::new("media", "set_volume")
            .param("level", i(args, "level")?.clamp(0, 100).to_string()),
        "change_volume" => Action::new("media", "volume_step")
            .param("delta", i(args, "delta")?.clamp(-100, 100).to_string()),
        "set_mute" => Action::new("media", if b(args, "muted")? { "mute" } else { "unmute" }),
        "set_brightness" => Action::new("screen", "brightness_set")
            .param("level", i(args, "level")?.clamp(0, 100).to_string()),
        "change_brightness" => Action::new("screen", "brightness_step")
            .param("delta", i(args, "delta")?.clamp(-100, 100).to_string()),
        "window" => match s(args, "command")? {
            "snap_left" => Action::new("window", "snap")
                .target("current")
                .param("side", "left"),
            "snap_right" => Action::new("window", "snap")
                .target("current")
                .param("side", "right"),
            "minimize" => Action::new("window", "minimize").target("current"),
            "maximize" => Action::new("window", "maximize").target("current"),
            "restore" => Action::new("window", "restore").target("current"),
            "close" => Action::new("window", "close").target("current"),
            "show_desktop" => Action::new("window", "show_desktop"),
            other => return Err(format!("unknown window command '{other}'")),
        },
        "take_screenshot" => Action::new("screen", "screenshot"),
        "media" => match s(args, "command")? {
            "play_pause" => Action::new("media", "play_pause"),
            "next" => Action::new("media", "next"),
            "previous" => Action::new("media", "previous"),
            other => return Err(format!("unknown media command '{other}'")),
        },
        "type_text" => Action::new("keyboard", "type").param("text", s(args, "text")?),
        "press_keys" => {
            Action::new("keyboard", "hotkey").param("keys", s(args, "keys")?.to_lowercase())
        }
        "start_timer" => Action::new("timer", "set")
            .param("seconds", i(args, "seconds")?.clamp(1, 86_400).to_string()),
        "cancel_timer" => Action::new("timer", "cancel"),
        "get_info" => match s(args, "what")? {
            "battery" => Action::new("info", "battery"),
            "system" => Action::new("info", "system"),
            "time" => Action::new("info", "time"),
            "date" => Action::new("info", "date"),
            "volume" => Action::new("info", "volume"),
            "timers" => Action::new("timer", "status"),
            other => return Err(format!("unknown info '{other}'")),
        },
        "power" => match s(args, "command")? {
            "lock" => Action::new("system", "lock"),
            // A tool call for the computer's power names the computer explicitly; the gate
            // still asks the user before anything happens.
            verb @ ("shutdown" | "restart" | "sign_out" | "sleep") => Action::new("system", verb)
                .target("computer")
                .param("power_target", "computer"),
            other => return Err(format!("unknown power command '{other}'")),
        },
        "wifi" => Action::new(
            "system",
            if b(args, "on")? {
                "wifi_on"
            } else {
                "wifi_off"
            },
        ),
        "undo_last" => return Ok(ToolCall::Undo),
        other => return Err(format!("Kayra has no tool called '{other}'")),
    };
    Ok(ToolCall::Action(action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kayra_policy::{Risk, classify};

    #[test]
    fn every_listed_tool_maps() {
        let samples = json!({
            "name": "notepad", "url": "https://example.com", "level": 30, "delta": -10,
            "muted": true, "command": "snap_left", "text": "hi", "keys": "ctrl+c",
            "seconds": 60, "what": "battery", "on": true
        });
        for tool in catalogue() {
            let mut args = samples.clone();
            match tool.name {
                "media" => args["command"] = json!("next"),
                "power" => args["command"] = json!("lock"),
                _ => {}
            }
            assert!(
                to_action(tool.name, &args).is_ok(),
                "{} did not map",
                tool.name
            );
            assert_eq!(tool.schema["type"], "object");
        }
    }

    #[test]
    fn brain_power_calls_still_need_a_yes() {
        let call = to_action("power", &json!({ "command": "shutdown" })).unwrap();
        let ToolCall::Action(a) = call else { panic!() };
        assert_eq!(classify(&a).risk, Risk::Confirm);
    }

    #[test]
    fn bad_arguments_are_explained() {
        assert!(to_action("open_website", &json!({ "url": "file:///c:/windows" })).is_err());
        assert!(
            to_action("set_volume", &json!({}))
                .unwrap_err()
                .contains("level")
        );
        assert!(to_action("format_disk", &json!({})).is_err());
    }
}
