//! Kyra's general browser commands on top of Open Browser Use.
//!
//! | command | does |
//! |---|---|
//! | `info` | OBU's name and version; fails when Chrome isn't connected |
//! | `tabs.list`, `tabs.active` | tabs as `{id, title, url, active}`, last used first |
//! | `tabs.activate`, `tabs.close`, `tabs.open`, `tabs.navigate`, `tabs.reload`, `tabs.back`, `tabs.forward`, `tabs.duplicate` | what they say |
//! | `page.*`, `chat.*`, `gmail.open`, `wa.do`, `meet.do` | a function of `page.js` in the tab |
//! | `history.search` | Chrome's history |
//!
//! A tab is chosen by `tabId`, by `match` (words in its title or address), or is the active one.

use crate::BrowserError;
use crate::obu::Obu;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Duration;

const PAGE_JS: &str = include_str!("page.js");
const MEET_SHARE_JS: &str = include_str!("meet_share.js");

fn chrome(text: impl Into<String>) -> BrowserError {
    BrowserError::Chrome(text.into())
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}

/// Which of OBU's tabs (last used first) is the one you are looking at: the one the front
/// Chrome window shows, else the last used.
fn active_index(tabs: &[Value], front: Option<&str>) -> usize {
    front
        .filter(|f| !f.is_empty())
        .and_then(|f| tabs.iter().position(|t| text(t, "title").trim() == f))
        .unwrap_or(0)
}

fn matches(tab: &Value, needle: &str) -> bool {
    let n = needle.trim().to_lowercase();
    !n.is_empty()
        && (text(tab, "title").to_lowercase().contains(&n)
            || text(tab, "url").to_lowercase().contains(&n))
}

/// The tab `args` choose.
fn choose<'a>(tabs: &'a [Value], args: &Value) -> Result<&'a Value, BrowserError> {
    let active = tabs.iter().find(|t| t["active"] == true);
    if let Some(id) = args["tabId"].as_u64() {
        return tabs
            .iter()
            .find(|t| t["id"] == id)
            .ok_or_else(|| chrome(format!("no tab matches {id}")));
    }
    let needle = text(args, "match");
    if needle.is_empty() {
        return active.ok_or_else(|| chrome("no active tab"));
    }
    active
        .filter(|t| matches(t, needle))
        .or_else(|| tabs.iter().find(|t| matches(t, needle)))
        .ok_or_else(|| chrome(format!("no tab matches {needle}")))
}

fn id_of(tab: &Value) -> Result<u64, BrowserError> {
    tab["id"].as_u64().ok_or_else(|| chrome("no such tab"))
}

/// Chrome's own pages (new tab, settings), which no extension can work in.
fn is_chromes_own(tab: &Value) -> bool {
    text(tab, "url").starts_with("chrome://")
}

async fn list(obu: &mut Obu, front: Option<&str>) -> Result<Vec<Value>, BrowserError> {
    let mut tabs: Vec<Value> = obu
        .rpc("getUserTabs", json!({}))
        .await?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let active = active_index(&tabs, front);
    for (i, t) in tabs.iter_mut().enumerate() {
        *t = json!({
            "id": t["id"], "title": text(t, "title"), "url": text(t, "url"), "active": i == active
        });
    }
    Ok(tabs)
}

/// The script that runs one function of `page.js`.
fn page_call(function: &str, args: &Value) -> String {
    format!("(() => {{\n{PAGE_JS}\nreturn {function}(...{args});\n}})()")
}

/// What `Runtime.evaluate` returned, or what the script threw.
fn evaluated(r: Value) -> Result<Value, BrowserError> {
    if let Some(e) = r.get("exceptionDetails") {
        let said = e["exception"]["description"]
            .as_str()
            .or(e["text"].as_str())
            .unwrap_or("the page refused");
        return Err(chrome(said.lines().next().unwrap_or(said)));
    }
    Ok(r["result"]["value"].clone())
}

/// Runs a script in the borrowed tab, in Kyra's own world or in the page's.
async fn evaluate(obu: &mut Obu, script: &str, own_world: bool) -> Result<Value, BrowserError> {
    let mut params = json!({
        "expression": script,
        "returnByValue": true,
        "awaitPromise": true,
        // As if you had pressed something: Meet's share button needs that.
        "userGesture": true
    });
    for attempt in 0..3 {
        if own_world {
            let tree = obu.cdp("Page.getFrameTree", json!({})).await?;
            let world = obu
                .cdp(
                    "Page.createIsolatedWorld",
                    json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "kyra" }),
                )
                .await;
            params["contextId"] = match world {
                Ok(w) => w["executionContextId"].clone(),
                // The page is changing under us; nothing has run yet.
                Err(BrowserError::Chrome(_)) if attempt < 2 => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
                Err(e) => return Err(e),
            };
        }
        match obu.cdp("Runtime.evaluate", params.clone()).await {
            // The page changed before the script started, so it is safe to try again.
            Err(BrowserError::Chrome(e))
                if e.contains("Cannot find context with specified id") && attempt < 2 => {}
            done => return evaluated(done?),
        }
    }
    Err(chrome("the page keeps changing"))
}

/// The function of `page.js` for a command, and its arguments.
fn page_function(cmd: &str, a: &Value) -> Option<(&'static str, Value)> {
    let s = |key: &str| text(a, key).to_owned();
    let n = |key: &str, default: u64| a[key].as_u64().unwrap_or(default);
    let yes = |key: &str| a[key] == true;
    let op = |default: &str| a["op"].as_str().unwrap_or(default).to_owned();
    Some(match cmd {
        "page.text" => ("pageText", json!([n("max", 15_000)])),
        "page.controls" => ("pageControls", json!([n("limit", 60)])),
        "page.click" => ("pageClick", json!([s("text"), n("nth", 1)])),
        "page.type" => (
            "pageType",
            json!([s("field"), s("text"), yes("submit"), yes("clear")]),
        ),
        "page.scroll" => (
            "pageScroll",
            json!([a["direction"].as_str().unwrap_or("down"), s("until"), "", 1]),
        ),
        "page.search" => ("pageSearch", json!([s("text"), yes("submit")])),
        "page.snapshot" => ("pageSnapshot", json!([n("max", 120), n("textMax", 1_500)])),
        "page.act" => ("pageAct", json!([op("click"), a])),
        "gmail.open" => (
            "gmailOpen",
            json!([
                a["which"].as_str().unwrap_or("first"),
                n("nth", 1),
                s("query")
            ]),
        ),
        "chat.list" => ("pageChatList", json!([n("max", 60)])),
        "chat.open" => ("pageChatOpen", json!([s("name")])),
        "chat.messages" => ("pageChatMessages", json!([n("limit", 30)])),
        "chat.composer" => ("pageChatComposer", json!([])),
        "chat.search" => (
            "pageChatSearch",
            json!([s("text"), n("max", 60), n("settleMs", 4_000)]),
        ),
        "wa.do" => ("pageWa", json!([op("last"), a])),
        "meet.do" => ("pageMeet", json!([op("people"), a])),
        _ => return None,
    })
}

/// chrome.exe, for the windows Open Browser Use can't open.
fn chrome_program() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"Google\Chrome\Application\chrome.exe"))
        .find(|p| p.is_file())
}

fn open_window(url: &str, incognito: bool) -> Result<Value, BrowserError> {
    // Only http(s) gets here (actions.rs), so an address can't be read as an option.
    let program = chrome_program().ok_or_else(|| chrome("chrome.exe wasn't found"))?;
    std::process::Command::new(program)
        .arg(if incognito {
            "--incognito"
        } else {
            "--new-window"
        })
        .arg(url)
        .spawn()
        .map_err(|e| chrome(e.to_string()))?;
    Ok(json!({ "url": url }))
}

async fn go(obu: &mut Obu, url: &str) -> Result<(), BrowserError> {
    let r = obu.cdp("Page.navigate", json!({ "url": url })).await?;
    obu.cdp("Page.bringToFront", json!({})).await?;
    match text(&r, "errorText") {
        // Aborted: the address was a download, or the page went somewhere else at once.
        "" | "net::ERR_ABORTED" => Ok(()),
        e => Err(chrome(e)),
    }
}

async fn open_tab(obu: &mut Obu, url: &str) -> Result<Value, BrowserError> {
    let id = obu.create().await?;
    let went = go(obu, url).await;
    obu.release().await;
    went.map(|()| json!({ "id": id, "url": url }))
}

async fn close_tabs(obu: &mut Obu, tabs: Vec<Value>) -> Result<Value, BrowserError> {
    let mut asked = Vec::new();
    let mut problem = None;
    for t in &tabs {
        let id = id_of(t)?;
        match obu.hold(id).await {
            Ok(()) => {
                // The tab may be gone before it can answer; the list below is the truth.
                let _ = obu.cdp("Page.close", json!({})).await;
                asked.push(id);
            }
            Err(e @ BrowserError::Chrome(_)) => problem = Some(e),
            Err(e) => return Err(e),
        }
    }
    let mut closed = 0;
    for _ in 0..10 {
        let left = list(obu, None).await?;
        closed = asked
            .iter()
            .filter(|id| !left.iter().any(|t| t["id"] == **id))
            .count();
        if closed == asked.len() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    obu.release().await;
    match problem {
        Some(e) if closed == 0 => Err(e),
        _ => Ok(json!({ "closed": closed })),
    }
}

/// Back (-1) or forward (1) in the borrowed tab's history.
async fn step_history(obu: &mut Obu, step: i64) -> Result<(), BrowserError> {
    let h = obu.cdp("Page.getNavigationHistory", json!({})).await?;
    let to = h["currentIndex"].as_i64().unwrap_or(0) + step;
    let entry = usize::try_from(to)
        .ok()
        .and_then(|i| h["entries"].get(i))
        .ok_or_else(|| chrome("there's no page to go to"))?;
    obu.cdp(
        "Page.navigateToHistoryEntry",
        json!({ "entryId": entry["id"] }),
    )
    .await
    .map(|_| ())
}

/// Runs one command. `front` is the title of the page in the front Chrome window, if known.
pub(crate) async fn run(
    obu: &mut Obu,
    front: Option<&str>,
    cmd: &str,
    args: &Value,
) -> Result<Value, BrowserError> {
    if let Some((function, call)) = page_function(cmd, args) {
        let tabs = list(obu, front).await?;
        obu.hold(id_of(choose(&tabs, args)?)?).await?;
        return evaluate(obu, &page_call(function, &call), true).await;
    }
    match cmd {
        "info" => obu.rpc("getInfo", json!({})).await,
        "tabs.list" => Ok(Value::Array(list(obu, front).await?)),
        "tabs.active" => {
            let tabs = list(obu, front).await?;
            choose(&tabs, &Value::Null).cloned()
        }
        "tabs.open" => match text(args, "where") {
            place @ ("window" | "incognito") => {
                open_window(text(args, "url"), place == "incognito")
            }
            _ => open_tab(obu, text(args, "url")).await,
        },
        "tabs.close" => {
            let tabs = list(obu, front).await?;
            let needle = text(args, "match");
            let chosen: Vec<Value> = if needle.is_empty() {
                vec![choose(&tabs, args)?.clone()]
            } else {
                tabs.into_iter().filter(|t| matches(t, needle)).collect()
            };
            if chosen.is_empty() {
                return Err(chrome(format!("no tab matches {needle}")));
            }
            if chosen.len() > 1 && args["all"] != true {
                return Ok(json!({ "closed": 0, "ambiguous": &chosen[..chosen.len().min(5)] }));
            }
            close_tabs(obu, chosen).await
        }
        "tabs.activate" | "tabs.navigate" | "tabs.reload" | "tabs.back" | "tabs.forward"
        | "tabs.duplicate" => {
            let tabs = list(obu, front).await?;
            let tab = choose(&tabs, args)?.clone();
            if cmd == "tabs.duplicate" {
                return open_tab(obu, text(&tab, "url")).await;
            }
            if cmd == "tabs.navigate" && is_chromes_own(&tab) {
                return open_tab(obu, text(args, "url")).await;
            }
            obu.hold(id_of(&tab)?).await?;
            let done = match cmd {
                "tabs.activate" => obu.cdp("Page.bringToFront", json!({})).await.map(|_| ()),
                "tabs.navigate" => go(obu, text(args, "url")).await,
                "tabs.reload" => obu.cdp("Page.reload", json!({})).await.map(|_| ()),
                "tabs.back" => step_history(obu, -1).await,
                _ => step_history(obu, 1).await,
            };
            obu.release().await;
            done.map(|()| tab)
        }
        "page.setMain" => {
            let tabs = list(obu, front).await?;
            obu.hold(id_of(choose(&tabs, args)?)?).await?;
            let script = format!(
                "(() => {{\n{MEET_SHARE_JS}\nwindow[{}] = {};\nreturn true;\n}})()",
                args["key"], args["value"]
            );
            evaluate(obu, &script, false).await
        }
        "history.search" => {
            let days = args["days"].as_i64().unwrap_or(7);
            let from = chrono::Utc::now() - chrono::Duration::days(days);
            obu.rpc(
                "getUserHistory",
                json!({
                    "query": text(args, "text"),
                    "limit": args["max"].as_u64().unwrap_or(10),
                    "from": from.format("%Y-%m-%dT%H:%M:%SZ").to_string()
                }),
            )
            .await
        }
        _ => Err(chrome(format!("unknown command {cmd}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs() -> Vec<Value> {
        vec![
            json!({ "id": 1, "title": "Docs", "url": "https://docs.example/", "active": false }),
            json!({ "id": 2, "title": "Lo-fi - YouTube", "url": "https://youtube.com/a", "active": true }),
            json!({ "id": 3, "title": "Cats - YouTube", "url": "https://youtube.com/b", "active": false }),
        ]
    }

    #[test]
    fn the_front_window_decides_the_active_tab() {
        let t = tabs();
        assert_eq!(active_index(&t, Some("Cats - YouTube")), 2);
        assert_eq!(active_index(&t, Some("Not a tab")), 0);
        assert_eq!(active_index(&t, None), 0);
    }

    #[test]
    fn choosing_a_tab() {
        let t = tabs();
        let id = |args: Value| choose(&t, &args).map(|t| t["id"].as_u64().unwrap());
        assert_eq!(id(json!({})), Ok(2));
        assert_eq!(id(json!({ "tabId": 3 })), Ok(3));
        assert_eq!(id(json!({ "match": "DOCS" })), Ok(1));
        // Of several matches, the one in front.
        assert_eq!(id(json!({ "match": "youtube" })), Ok(2));
        assert_eq!(
            id(json!({ "match": "netflix" })),
            Err(chrome("no tab matches netflix"))
        );
        assert!(id(json!({ "tabId": 9 })).is_err());
    }

    #[test]
    fn every_page_function_exists() {
        for cmd in [
            "page.text",
            "page.controls",
            "page.click",
            "page.type",
            "page.scroll",
            "page.search",
            "page.snapshot",
            "page.act",
            "gmail.open",
            "chat.list",
            "chat.open",
            "chat.messages",
            "chat.composer",
            "chat.search",
            "wa.do",
            "meet.do",
        ] {
            let (function, _) = page_function(cmd, &json!({})).expect(cmd);
            assert!(
                PAGE_JS.contains(&format!("function {function}(")),
                "{function} is not in page.js"
            );
        }
    }

    #[test]
    fn arguments_are_data_not_script() {
        let (f, args) =
            page_function("page.click", &json!({ "text": "\"); alert(1); (\"" })).unwrap();
        assert!(page_call(f, &args).contains(r#"pageClick(...["\"); alert(1); (\"",1])"#));
    }

    #[test]
    fn script_errors_are_one_line() {
        let r = json!({ "exceptionDetails": { "text": "Uncaught", "exception": { "description": "TypeError: x\n    at <anonymous>" } } });
        assert_eq!(evaluated(r), Err(chrome("TypeError: x")));
    }
}
