//! Browser actions: what each `browser.*` [`Action`] asks the extension to do, and the
//! sentence that comes back.
//!
//! These are deliberately few and general (tabs, read, click, type, scroll, search, history,
//! bookmarks). The brain combines them: "summarize this page" is `page_read` plus Claude, and
//! "reply to the latest email saying thanks" is `page_click` and `page_type` in a row. The
//! extension can do much more (`extension/kayra-bridge/background.js`); add a verb here when a
//! general one is missing, not one per site.
//!
//! Every verb here runs only after the safety gate allowed it. Verbs and their parameters:
//!
//! | verb | target | params |
//! |---|---|---|
//! | `status` | | |
//! | `extension_update` | | |
//! | `tabs_list` | | `detail=full` lists ids and addresses (for the brain) |
//! | `tab_switch` | text in the title or address | `position` (1-based, -1 last), `tab_id` |
//! | `tab_close` | text, or none for the current tab | `all=true`, `position`, `tab_id` |
//! | `tabs_close_others` | | |
//! | `tab_open` | `https://` address | `where` = tab, window, incognito, next |
//! | `tab_navigate` | `https://` address | tab selection* |
//! | `tab_reload`, `tab_back`, `tab_forward`, `tab_pin`, `tab_duplicate` | | tab selection* |
//! | `tab_mute`, `tab_unmute` | | tab selection* |
//! | `tab_reopen` | | |
//! | `page_read` | | tab selection* |
//! | `page_controls` | | tab selection* |
//! | `page_click` | the control's name | `nth`, tab selection* |
//! | `page_type` | | `field`, `text`, `submit`, `clear`, tab selection* |
//! | `page_scroll` | | `direction` (up, down, top, bottom), `until` |
//! | `page_search` | | `text`, tab selection* |
//! | `history_search`, `bookmarks_search` | | `text`, `days` (history) |
//!
//! *tab selection: `tab` (text in the title or address) or `tab_id`; the active tab otherwise.
//!
//! The page agent's verbs (`page_look`, `page_act`) are in `agent.rs`; Gmail, WhatsApp Web and
//! Google Meet verbs in `sites.rs`.

use crate::{Bridge, BridgeError};
use kayra_policy::{Action, ActionResult};
use serde_json::{Map, Value, json};

/// The most page text handed to the brain in one read.
const PAGE_TEXT_MAX: u64 = 12_000;

const NOT_CONNECTED: &str = "Chrome isn't connected to me. Open Chrome, and if it's already open, check that the Kayra Bridge extension is turned on in chrome://extensions.";

/// Runs one browser action the gate allowed.
pub async fn run(bridge: &Bridge, action: &Action) -> ActionResult {
    match run_inner(bridge, action).await {
        Ok(result) => result,
        Err(BridgeError::NotConnected) => ActionResult::failed(NOT_CONNECTED),
        Err(BridgeError::Timeout) => ActionResult::failed("Chrome didn't answer in time."),
        Err(BridgeError::Disconnected) => {
            ActionResult::failed("Chrome disconnected before it finished.")
        }
        Err(BridgeError::Extension(e)) => extension_error(action, &e),
    }
}

fn extension_error(action: &Action, error: &str) -> ActionResult {
    if error.starts_with("no tab matches") {
        let what = action
            .target
            .as_deref()
            .or(action.get("tab"))
            .unwrap_or("that");
        return ActionResult::not_found(format!("I can't find a tab for {what}."));
    }
    if error.starts_with("unknown command") {
        return ActionResult::failed(
            "The Kayra Bridge extension is out of date. Say \"update the browser extension\" and try again in a few seconds.",
        );
    }
    if error.contains("Cannot access") || error.contains("cannot be scripted") {
        return ActionResult::failed(
            "Chrome doesn't let extensions work on this page (for example a chrome:// page or the Web Store).",
        );
    }
    ActionResult::failed(format!("Chrome said: {error}"))
}

/// `tab` / `tab_id` params -> the extension's `match` / `tabId`.
pub(crate) fn tab_args(action: &Action) -> Map<String, Value> {
    let mut args = Map::new();
    if let Some(id) = action.get("tab_id").and_then(|v| v.parse::<u64>().ok()) {
        args.insert("tabId".into(), json!(id));
    } else if let Some(m) = action.get("tab").filter(|m| !m.trim().is_empty()) {
        args.insert("match".into(), json!(m));
    }
    args
}

fn flag(action: &Action, key: &str) -> bool {
    matches!(action.get(key), Some("true" | "yes" | "1"))
}

pub(crate) fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

pub(crate) fn short(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}…", cut.trim_end())
}

fn host(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

/// Spoken list: "a, b and c".
pub(crate) fn spoken_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The tab at a 1-based position in the window the user is in (-1 = the last one).
async fn tab_at(bridge: &Bridge, position: i64) -> Result<Option<Value>, BridgeError> {
    let active = bridge.call("tabs.active", json!({})).await?;
    let window = active.get("windowId").cloned().unwrap_or(Value::Null);
    let mut tabs: Vec<Value> = bridge
        .call("tabs.list", json!({}))
        .await?
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t.get("windowId") == Some(&window))
        .collect();
    tabs.sort_by_key(|t| t.get("index").and_then(Value::as_i64).unwrap_or(0));
    let len = tabs.len() as i64;
    let index = if position < 0 {
        len + position
    } else {
        position - 1
    };
    Ok((0..len)
        .contains(&index)
        .then(|| tabs.swap_remove(index as usize)))
}

/// Resolves `position` (if any) into a `tabId`; otherwise the usual tab selection.
async fn selected_tab(
    bridge: &Bridge,
    action: &Action,
) -> Result<Result<Map<String, Value>, ActionResult>, BridgeError> {
    if let Some(pos) = action.get("position").and_then(|p| p.parse::<i64>().ok()) {
        return Ok(match tab_at(bridge, pos).await? {
            Some(tab) => {
                let mut args = Map::new();
                args.insert("tabId".into(), tab["id"].clone());
                Ok(args)
            }
            None => Err(ActionResult::not_found("There's no tab at that position.")),
        });
    }
    let mut args = tab_args(action);
    if let Some(t) = action.target.as_deref().filter(|t| !t.trim().is_empty())
        && !args.contains_key("tabId")
    {
        args.insert("match".into(), json!(t));
    }
    Ok(Ok(args))
}

async fn run_inner(bridge: &Bridge, action: &Action) -> Result<ActionResult, BridgeError> {
    if let Some(result) = crate::agent::run(bridge, action).await {
        return result;
    }
    if let Some(result) = crate::sites::run(bridge, action).await {
        return result;
    }
    let target = action.target.as_deref().unwrap_or("").trim();
    let result = match action.verb.as_str() {
        "status" => {
            return Ok(match bridge.version() {
                Some(v) => ActionResult::ok(format!("Chrome is connected (Kayra Bridge {v}).")),
                None if bridge.connected() => ActionResult::ok("Chrome is connected."),
                None => ActionResult::failed(NOT_CONNECTED),
            });
        }
        "extension_update" => {
            bridge.call("runtime.reload", json!({})).await?;
            ActionResult::ok(
                "Reloading the Kayra Bridge extension. It reconnects in a few seconds.",
            )
        }
        "tabs_list" => {
            let tabs = bridge.call("tabs.list", json!({})).await?;
            let tabs = tabs.as_array().cloned().unwrap_or_default();
            if flag(action, "detail") || action.get("detail") == Some("full") {
                let lines: Vec<String> = tabs
                    .iter()
                    .map(|t| {
                        format!(
                            "tab_id {}: {} ({}){}",
                            t["id"],
                            short(str_of(t, "title"), 90),
                            host(str_of(t, "url")),
                            if t["active"] == true { " [active]" } else { "" }
                        )
                    })
                    .collect();
                ActionResult::ok(format!("{} tabs open:\n{}", tabs.len(), lines.join("\n")))
            } else {
                let titles: Vec<String> = tabs
                    .iter()
                    .take(8)
                    .map(|t| short(str_of(t, "title"), 40))
                    .collect();
                let more = tabs.len().saturating_sub(titles.len());
                let mut list = spoken_list(&titles);
                if more > 0 {
                    list = format!("{}, and {more} more", titles.join(", "));
                }
                match tabs.len() {
                    0 => ActionResult::ok("There are no tabs open."),
                    1 => ActionResult::ok(format!("You have one tab open: {list}.")),
                    n => ActionResult::ok(format!("You have {n} tabs open: {list}.")),
                }
            }
        }
        "tab_switch" => match selected_tab(bridge, action).await? {
            Err(not_found) => not_found,
            Ok(args) => {
                let tab = bridge.call("tabs.activate", Value::Object(args)).await?;
                ActionResult::ok(format!("Switched to {}.", short(str_of(&tab, "title"), 60)))
            }
        },
        "tab_close" => match selected_tab(bridge, action).await? {
            Err(not_found) => not_found,
            Ok(mut args) => {
                if flag(action, "all") {
                    args.insert("all".into(), json!(true));
                }
                let r = bridge.call("tabs.close", Value::Object(args)).await?;
                if let Some(options) = r.get("ambiguous").and_then(Value::as_array) {
                    let titles: Vec<String> = options
                        .iter()
                        .map(|t| short(str_of(t, "title"), 40))
                        .collect();
                    ActionResult::ambiguous(format!(
                        "{} tabs match: {}. Which one? Or say close all {target} tabs.",
                        titles.len(),
                        spoken_list(&titles)
                    ))
                } else {
                    match r.get("closed").and_then(Value::as_u64).unwrap_or(0) {
                        0 => ActionResult::not_found("No tab was closed."),
                        1 => ActionResult::ok("Closed it."),
                        n => ActionResult::ok(format!("Closed {n} tabs.")),
                    }
                }
            }
        },
        "tabs_close_others" => {
            let r = bridge
                .call("tabs.close", json!({ "exceptActive": true }))
                .await?;
            let n = r.get("closed").and_then(Value::as_u64).unwrap_or(0);
            ActionResult::ok(format!(
                "Closed {n} other tab{}. Pinned tabs stay.",
                if n == 1 { "" } else { "s" }
            ))
        }
        "tab_open" => {
            if !is_web_address(target) {
                return Ok(ActionResult::blocked("I only open web addresses."));
            }
            let place = action.get("where").unwrap_or("tab");
            let place = if ["tab", "window", "incognito", "next"].contains(&place) {
                place
            } else {
                "tab"
            };
            bridge
                .call("tabs.open", json!({ "url": target, "where": place }))
                .await?;
            ActionResult::ok("Opened it.")
        }
        "tab_navigate" => {
            if !is_web_address(target) {
                return Ok(ActionResult::blocked("I only open web addresses."));
            }
            let mut args = tab_args(action);
            args.insert("url".into(), json!(target));
            bridge.call("tabs.navigate", Value::Object(args)).await?;
            ActionResult::ok("Done.")
        }
        verb @ ("tab_reload" | "tab_back" | "tab_forward" | "tab_duplicate") => {
            let cmd = format!("tabs.{}", verb.trim_start_matches("tab_"));
            bridge.call(&cmd, Value::Object(tab_args(action))).await?;
            ActionResult::ok("Done.")
        }
        "tab_pin" => {
            let r = bridge
                .call("tabs.pin", Value::Object(tab_args(action)))
                .await?;
            ActionResult::ok(if r["pinned"] == true {
                "Pinned it."
            } else {
                "Unpinned it."
            })
        }
        verb @ ("tab_mute" | "tab_unmute") => {
            let mut args = tab_args(action);
            args.insert("on".into(), json!(verb == "tab_mute"));
            bridge.call("tabs.mute", Value::Object(args)).await?;
            ActionResult::ok(if verb == "tab_mute" {
                "Muted the tab."
            } else {
                "Unmuted the tab."
            })
        }
        "tab_reopen" => {
            let r = bridge.call("tabs.restore", json!({})).await?;
            if r["restored"] == true {
                let title = str_of(&r, "title");
                if title.is_empty() {
                    ActionResult::ok("Reopened it.")
                } else {
                    ActionResult::ok(format!("Reopened {}.", short(title, 60)))
                }
            } else {
                ActionResult::not_found("There's nothing to reopen.")
            }
        }
        "page_read" => {
            let mut args = tab_args(action);
            args.insert("max".into(), json!(PAGE_TEXT_MAX));
            let r = bridge.call("page.text", Value::Object(args)).await?;
            let text = str_of(&r, "text").trim();
            if text.is_empty() {
                ActionResult::not_found("I couldn't read any text on that page.")
            } else {
                ActionResult::ok(format!(
                    "Page: {}\nAddress: {}\n\n{text}",
                    str_of(&r, "title"),
                    str_of(&r, "url")
                ))
            }
        }
        "page_controls" => {
            let mut args = tab_args(action);
            args.insert("limit".into(), json!(60));
            let r = bridge.call("page.controls", Value::Object(args)).await?;
            let names: Vec<String> = r
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|c| str_of(c, "name").to_owned())
                .filter(|n| !n.is_empty())
                .collect();
            if names.is_empty() {
                ActionResult::not_found("I don't see anything to click on this page.")
            } else {
                ActionResult::ok(format!("You can click: {}.", names.join(", ")))
            }
        }
        "page_click" => {
            if target.is_empty() {
                return Ok(ActionResult::failed("What should I click?"));
            }
            let mut args = tab_args(action);
            args.insert("text".into(), json!(target));
            let nth = action
                .get("nth")
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(1)
                .max(1);
            args.insert("nth".into(), json!(nth));
            let r = bridge.call("page.click", Value::Object(args)).await?;
            if r["clicked"] == true {
                ActionResult::ok(format!("Clicked {}.", short(str_of(&r, "label"), 60)))
            } else {
                ActionResult::not_found(format!(
                    "I can't find {target} on this page. Say \"what can I click here\" to hear the names."
                ))
            }
        }
        "page_type" => {
            let text = action.get("text").unwrap_or("");
            let mut args = tab_args(action);
            args.insert("field".into(), json!(action.get("field").unwrap_or("")));
            args.insert("text".into(), json!(text));
            args.insert("submit".into(), json!(flag(action, "submit")));
            args.insert("clear".into(), json!(flag(action, "clear")));
            let r = bridge.call("page.type", Value::Object(args)).await?;
            if r["typed"] == true {
                ActionResult::ok(format!("Typed it into {}.", short(str_of(&r, "field"), 40)))
            } else if str_of(&r, "reason").contains("password") {
                ActionResult::blocked(
                    "That's a password or payment field, and I never type into those.",
                )
            } else {
                ActionResult::not_found("I can't find that field on this page.")
            }
        }
        "page_scroll" => {
            let mut args = tab_args(action);
            args.insert(
                "direction".into(),
                json!(action.get("direction").unwrap_or("down")),
            );
            args.insert("until".into(), json!(action.get("until").unwrap_or("")));
            let r = bridge.call("page.scroll", Value::Object(args)).await?;
            if r["found"] == false {
                ActionResult::not_found("I scrolled but didn't find it.")
            } else if r["moved"] == false && r["scrolled"] == false {
                ActionResult::ok("It can't scroll any further.")
            } else {
                ActionResult::ok("Done.")
            }
        }
        "page_search" => {
            let text = action.get("text").unwrap_or(target);
            let mut args = tab_args(action);
            args.insert("text".into(), json!(text));
            args.insert("submit".into(), json!(true));
            let r = bridge.call("page.search", Value::Object(args)).await?;
            if r["searched"] == true {
                ActionResult::ok(format!("Searched for {text}."))
            } else {
                ActionResult::not_found("This page has no search box I can use.")
            }
        }
        verb @ ("history_search" | "bookmarks_search") => {
            let text = action.get("text").unwrap_or(target);
            let mut args = json!({ "text": text, "max": 10 });
            if verb == "history_search" {
                let days = action
                    .get("days")
                    .and_then(|d| d.parse::<u64>().ok())
                    .unwrap_or(7)
                    .clamp(1, 90);
                args["days"] = json!(days);
            }
            let cmd = if verb == "history_search" {
                "history.search"
            } else {
                "bookmarks.search"
            };
            let items = bridge.call(cmd, args).await?;
            let lines: Vec<String> = items
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|i| format!("{} ({})", short(str_of(i, "title"), 80), str_of(i, "url")))
                .collect();
            if lines.is_empty() {
                ActionResult::not_found("Nothing matched.")
            } else {
                ActionResult::ok(lines.join("\n"))
            }
        }
        other => ActionResult::failed(format!("Kayra has no browser action called {other}.")),
    };
    Ok(result)
}

/// Only ordinary web addresses: never `javascript:`, `file:`, `data:` or `chrome:`.
pub fn is_web_address(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://")) && lower.len() > 10
}

/// Browser verbs whose results are page content, history or titles. The core keeps their
/// text out of the audit log.
pub fn returns_private_text(action: &Action) -> bool {
    action.domain == "browser"
        && matches!(
            action.verb.as_str(),
            "page_read"
                | "page_controls"
                | "page_look"
                | "history_search"
                | "bookmarks_search"
                | "tabs_list"
                | "gmail_open"
                | "chat_list"
                | "chat_read"
                | "meet_action"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kayra_policy::Status;
    use std::time::Duration;

    fn fake() -> Bridge {
        let bridge = Bridge::new(Duration::from_secs(1));
        let ext = bridge.loopback();
        ext.hello("1.16.1");
        ext.serve(|cmd, args| {
            let tabs = json!([
                { "id": 11, "title": "Inbox (3) - Gmail", "url": "https://mail.google.com/mail/u/0/", "active": true, "windowId": 1, "index": 0 },
                { "id": 12, "title": "Lo-fi beats - YouTube", "url": "https://www.youtube.com/watch?v=1", "active": false, "windowId": 1, "index": 1 },
                { "id": 13, "title": "Rust docs", "url": "https://doc.rust-lang.org/", "active": false, "windowId": 1, "index": 2 },
                { "id": 14, "title": "Other window", "url": "https://example.com/", "active": true, "windowId": 2, "index": 0 }
            ]);
            match cmd {
                "tabs.list" => Ok(tabs),
                "tabs.active" => Ok(tabs[0].clone()),
                "tabs.activate" => {
                    let found = tabs.as_array().unwrap().iter().find(|t| {
                        t["id"] == args["tabId"]
                            || args["match"].as_str().is_some_and(|m| {
                                t["title"].as_str().unwrap().to_lowercase().contains(m)
                            })
                    });
                    found.cloned().ok_or_else(|| format!("no tab matches {}", args["match"]))
                }
                "tabs.close" if args["match"] == "youtube" => {
                    Ok(json!({ "closed": 1, "titles": ["Lo-fi beats - YouTube"] }))
                }
                "tabs.close" if args["match"] == "google" && args["all"] != true => Ok(
                    json!({ "closed": 0, "ambiguous": [{ "title": "Inbox" }, { "title": "Docs" }] }),
                ),
                "tabs.close" => Ok(json!({ "closed": 2 })),
                "page.text" => Ok(json!({ "title": "T", "url": "https://x.test/", "text": "Hello page" })),
                "page.click" if args["text"] == "Sent" => Ok(json!({ "clicked": true, "label": "Sent" })),
                "page.click" => Ok(json!({ "clicked": false, "reason": "not found" })),
                "page.type" => Ok(json!({ "typed": false, "reason": "password or payment field — Kayra never types into those" })),
                _ => Err(format!("unknown command {cmd}")),
            }
        });
        bridge
    }

    #[tokio::test]
    async fn tabs() {
        let b = fake();
        let r = run(&b, &Action::new("browser", "tabs_list")).await;
        assert!(
            r.message.starts_with("You have 4 tabs open: Inbox"),
            "{}",
            r.message
        );
        let r = run(
            &b,
            &Action::new("browser", "tabs_list").param("detail", "full"),
        )
        .await;
        assert!(
            r.message.contains("tab_id 12: Lo-fi beats"),
            "{}",
            r.message
        );

        let r = run(&b, &Action::new("browser", "tab_switch").target("youtube")).await;
        assert_eq!(r.message, "Switched to Lo-fi beats - YouTube.");
        let r = run(&b, &Action::new("browser", "tab_switch").target("netflix")).await;
        assert_eq!(r.status, Status::NotFound);
        // Positions count in the user's window only.
        let r = run(
            &b,
            &Action::new("browser", "tab_switch").param("position", "-1"),
        )
        .await;
        assert_eq!(r.message, "Switched to Rust docs.");
        let r = run(
            &b,
            &Action::new("browser", "tab_switch").param("position", "9"),
        )
        .await;
        assert_eq!(r.status, Status::NotFound);

        let r = run(&b, &Action::new("browser", "tab_close").target("youtube")).await;
        assert_eq!(r.message, "Closed it.");
        let r = run(&b, &Action::new("browser", "tab_close").target("google")).await;
        assert_eq!(r.status, Status::Ambiguous);
        assert!(r.message.contains("Inbox and Docs"), "{}", r.message);
        let r = run(
            &b,
            &Action::new("browser", "tab_close")
                .target("google")
                .param("all", "true"),
        )
        .await;
        assert_eq!(r.message, "Closed 2 tabs.");
    }

    #[tokio::test]
    async fn page() {
        let b = fake();
        let r = run(&b, &Action::new("browser", "page_read")).await;
        assert!(r.message.ends_with("Hello page"));
        let r = run(&b, &Action::new("browser", "page_click").target("Sent")).await;
        assert_eq!(r.message, "Clicked Sent.");
        let r = run(&b, &Action::new("browser", "page_click").target("Nope")).await;
        assert_eq!(r.status, Status::NotFound);
        let r = run(
            &b,
            &Action::new("browser", "page_type")
                .param("field", "password")
                .param("text", "x"),
        )
        .await;
        assert_eq!(r.status, Status::Blocked);
        // A command the extension doesn't know means the extension is old.
        let r = run(&b, &Action::new("browser", "page_controls")).await;
        assert!(r.message.contains("out of date"), "{}", r.message);
        let r = run(
            &b,
            &Action::new("browser", "tab_open").target("javascript:alert(1)"),
        )
        .await;
        assert_eq!(r.status, Status::Blocked);
    }

    #[tokio::test]
    async fn status_and_not_connected() {
        let b = fake();
        let r = run(&b, &Action::new("browser", "status")).await;
        assert_eq!(r.message, "Chrome is connected (Kayra Bridge 1.16.1).");
        let off = Bridge::new(Duration::from_secs(1));
        let r = run(&off, &Action::new("browser", "tabs_list")).await;
        assert_eq!(r.status, Status::Failed);
        assert!(r.message.starts_with("Chrome isn't connected"));
    }
}
