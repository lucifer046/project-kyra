use crate::action::Action;
use crate::shell::classify_shell;

/// Policy verdict. There is no fourth value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    Allow,
    Confirm,
    Deny,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Allow => "ALLOW",
            Risk::Confirm => "CONFIRM",
            Risk::Deny => "DENY",
        }
    }
}

/// A verdict and its reason. The reason goes to the audit log and, on DENY, to the sentence
/// the user hears: a refusal nobody understands looks exactly like a bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub risk: Risk,
    pub reason: String,
}

impl Verdict {
    pub(crate) fn new(risk: Risk, reason: impl Into<String>) -> Self {
        Self {
            risk,
            reason: reason.into(),
        }
    }
    pub(crate) fn allow() -> Self {
        Self::new(Risk::Allow, "")
    }
}

/// Irreversible, session-wide, data-destroying, or things that spend, send or publish.
/// Ported from the Python `_CONFIRM_ACTIONS` set (V22); Linux-only entries removed.
const CONFIRM_ACTIONS: &[&str] = &[
    "system.shutdown",
    "system.restart",
    "system.sign_out",
    "system.sleep",
    "system.wifi_off",
    "file.delete",
    "file.move",
    "app.kill",
    "window.close_all",
    "system.install",
    "system.uninstall",
    "system.wifi_forget",
    "system.close_except",
    "system.close_hog",
    "browser.tabs_close_others",
    "browser.tabs_close_side",
    "email.send",
    "calendar.add",
    "meet.share",
    "meet.record",
    "diagnose.fix",
    "dev.git_commit",
    "email.delete",
    "email.spam",
    "browser.form_submit",
    "browser.profile_clear",
    "browser.video_subscribe",
    "browser.chat_send",
    "learning.forget_all",
    "memory.forget_all",
    "backup.restore",
];

/// Never from a voice command or a brain tool call, whatever the phrasing.
const DENY_ACTIONS: &[&str] = &[
    "file.delete_recursive_system",
    "system.disable_security",
    "system.registry_write",
    "system.power_ambiguous",
    "system.power_kayra",
];

const POWER_VERBS: &[&str] = &["shutdown", "restart", "sign_out", "sleep"];

/// Buttons that destroy, spend or send. A click on one is confirmed.
const RISKY_CLICK_WORDS: &[&str] = &[
    "delete",
    "remove",
    "uninstall",
    "erase",
    "format",
    "wipe",
    "reset",
    "discard",
    "clear all",
    "empty trash",
    "permanently",
    "send",
    "pay",
    "purchase",
    "buy",
    "order",
    "checkout",
    "transfer",
    "confirm",
    "submit",
    "publish",
    "post",
    "sign out",
    "log out",
    "logout",
    "shut down",
    "shutdown",
    "restart",
    "reboot",
    "factory",
    "overwrite",
    "replace all",
    "revoke",
    "unsubscribe",
    "block",
    "ban",
    "kick",
];

/// Decision D1 (2026-11-11): shopping is search and open only. Cart, checkout and pay
/// controls are refused outright, not confirmed.
const SHOPPING_STOP: &[&str] = &[
    "add to cart",
    "add to bag",
    "add to basket",
    "add to trolley",
    "add to my cart",
    "add this to cart",
    "add it to cart",
    "add item to cart",
    "buy now",
    "buy it now",
    "buy this",
    "buy it",
    "proceed to checkout",
    "proceed to buy",
    "proceed to pay",
    "checkout",
    "check out",
    "place order",
    "place your order",
    "place the order",
    "place an order",
    "order now",
    "pay now",
    "make payment",
    "make a payment",
    "go to cart",
    "go to my cart",
    "view cart",
    "view my cart",
    "one-click buy",
    "one click buy",
];

pub(crate) const SHOPPING_REFUSAL: &str =
    "I only search and open products. Adding to a cart, checking out and paying are for you to do";

/// True when `phrase` occurs in `text` on word boundaries. Case-insensitive.
pub(crate) fn has_phrase(text: &str, phrase: &str) -> bool {
    let text = text.to_lowercase();
    let mut start = 0;
    while let Some(pos) = text[start..].find(phrase) {
        let begin = start + pos;
        let end = begin + phrase.len();
        let before_ok = text[..begin]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after_ok = text[end..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        start = begin + phrase.len().max(1);
        if start >= text.len() {
            break;
        }
    }
    false
}

fn is_click_on_text(action: &Action) -> bool {
    (action.domain == "mouse" && action.verb.ends_with("_text"))
        || action.key() == "browser.page_click"
        || (action.key() == "browser.page_act" && action.get("op").unwrap_or("click") == "click")
}

/// Pressing or ticking these agrees, accepts or declares something for the user, which is
/// theirs to do (terms, consent, age, "I certify"). Refused, not confirmed.
const AGREE_CLICK: &[&str] = &[
    "agree",
    "i accept",
    "accept terms",
    "accept the terms",
    "accept and continue",
    "consent",
    "certify",
    "declare",
];

/// A box ticked for the user: the words above, and boxes about terms, age or confirming facts.
const AGREE_TICK: &[&str] = &[
    "terms",
    "accept",
    "conditions",
    "privacy policy",
    "i confirm",
    "i am over",
    "i'm over",
    "years or older",
    "years of age",
    "18+",
];

pub(crate) const AGREE_REFUSAL: &str =
    "agreeing to terms, giving consent or declaring something is yours to do";

fn agrees(label: &str, tick: bool) -> bool {
    AGREE_CLICK.iter().any(|p| has_phrase(label, p))
        || (tick && AGREE_TICK.iter().any(|p| has_phrase(label, p)))
}

/// Field names Kayra never types into, whoever asks.
const SECRET_FIELDS: &[&str] = &[
    "password",
    "passcode",
    "passwd",
    "pin",
    "otp",
    "one time",
    "verification code",
    "security code",
    "cvv",
    "cvc",
    "card number",
    "credit card",
    "debit card",
    "upi",
];

/// Browser rules that depend on parameters (the fixed ones are in the lists above).
fn classify_browser(action: &Action) -> Option<Verdict> {
    match action.verb.as_str() {
        "tab_open" | "tab_navigate" => {
            let url = action
                .target
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Some(Verdict::new(
                    Risk::Deny,
                    "only ordinary web addresses can be opened in Chrome",
                ));
            }
            None
        }
        "tab_close" if action.get("all") == Some("true") => Some(Verdict::new(
            Risk::Confirm,
            "that closes every matching tab at once",
        )),
        "page_act" => {
            let label = action.target.as_deref().unwrap_or("").to_lowercase();
            let op = action.get("op").unwrap_or("click");
            match op {
                "check" if agrees(&label, true) => Some(Verdict::new(Risk::Deny, AGREE_REFUSAL)),
                "type" if SECRET_FIELDS.iter().any(|p| has_phrase(&label, p)) => {
                    Some(Verdict::new(
                        Risk::Deny,
                        "Kayra never types passwords, codes or card details",
                    ))
                }
                "press" => {
                    let key = action.get("key").unwrap_or("Enter").to_lowercase();
                    let searching = ["search", "find", "filter", "query"]
                        .iter()
                        .any(|w| label.contains(w));
                    (key == "enter" && !searching).then(|| {
                        Verdict::new(Risk::Confirm, "pressing Enter there may send or submit it")
                    })
                }
                "click" | "type" | "select" | "uncheck" | "scroll" => None,
                "check" => None,
                _ => Some(Verdict::new(
                    Risk::Deny,
                    "that isn't something Kayra does on a page",
                )),
            }
        }
        "chat_action" => match action.get("op").unwrap_or("") {
            "react" => Some(Verdict::new(
                Risk::Confirm,
                "a reaction is seen by the people in that chat",
            )),
            "call" => Some(Verdict::new(Risk::Confirm, "that starts a call")),
            _ => None,
        },
        "meet_action" => match action.get("op").unwrap_or("") {
            "chat" => Some(Verdict::new(
                Risk::Confirm,
                "everyone in the call sees that message",
            )),
            "leave" => Some(Verdict::new(Risk::Confirm, "that leaves the call")),
            "share" => Some(Verdict::new(
                Risk::Confirm,
                "everyone in the call will see what you share",
            )),
            _ => None,
        },
        "page_type" => {
            let field = action.get("field").unwrap_or("").to_lowercase();
            if SECRET_FIELDS.iter().any(|p| has_phrase(&field, p)) {
                return Some(Verdict::new(
                    Risk::Deny,
                    "Kayra never types passwords, codes or card details",
                ));
            }
            let searching = ["search", "find", "filter", "query"]
                .iter()
                .any(|w| field.contains(w));
            if action.get("submit") == Some("true") && !searching {
                return Some(Verdict::new(
                    Risk::Confirm,
                    "pressing Enter there may send or submit it",
                ));
            }
            None
        }
        _ => None,
    }
}

/// The policy verdict for a structured action.
pub fn classify(action: &Action) -> Verdict {
    let key = action.key();

    if DENY_ACTIONS.contains(&key.as_str()) {
        return Verdict::new(Risk::Deny, format!("{key} is never permitted"));
    }

    // Shell: the verdict depends on the command, not on the fact that it is shell.
    if action.domain == "shell" {
        let command = action
            .get("command")
            .or(action.target.as_deref())
            .unwrap_or("");
        return classify_shell(command);
    }

    // The power-target gate. The router refuses to build system.shutdown without an explicit
    // computer target, and this re-checks it, because a verdict that depends on one function
    // having been called correctly is not a policy.
    if action.domain == "system" && POWER_VERBS.contains(&action.verb.as_str()) {
        let target = action.get("power_target").unwrap_or("nothing");
        if target != "computer" {
            return Verdict::new(
                Risk::Deny,
                format!(
                    "a power action needs the computer named explicitly; this one resolved to {target}"
                ),
            );
        }
    }

    if CONFIRM_ACTIONS.contains(&key.as_str()) {
        return Verdict::new(
            Risk::Confirm,
            format!("{key} is irreversible or affects the whole session"),
        );
    }

    // Brightness near 0 can leave the display unreadable. The Python version asked for every
    // absolute brightness change; the rebuild asks only where the risk is (10% or lower).
    if key == "screen.brightness_set" {
        let level = action
            .get("level")
            .and_then(|l| l.parse::<i64>().ok())
            .unwrap_or(0);
        if level <= 10 {
            return Verdict::new(
                Risk::Confirm,
                "a brightness this low can make the screen unreadable",
            );
        }
    }

    if is_click_on_text(action) {
        let label = action.target.as_deref().unwrap_or("");
        if SHOPPING_STOP.iter().any(|p| has_phrase(label, p)) {
            return Verdict::new(Risk::Deny, SHOPPING_REFUSAL);
        }
        if action.domain == "browser" && agrees(label, false) {
            return Verdict::new(Risk::Deny, AGREE_REFUSAL);
        }
        if RISKY_CLICK_WORDS.iter().any(|p| has_phrase(label, p)) {
            return Verdict::new(
                Risk::Confirm,
                "that button sounds like it deletes, sends or pays for something",
            );
        }
    }

    if action.domain == "browser"
        && let Some(verdict) = classify_browser(action)
    {
        return verdict;
    }

    // Kayra opens the folder of its own copy of the Chrome extension, and no other folder.
    if key == "kayra.open_extension_folder" {
        let path = action.target.as_deref().unwrap_or("").to_lowercase();
        let path = path.trim_end_matches(['\\', '/']);
        if !path.ends_with("kayra-bridge") || path.contains("..") {
            return Verdict::new(
                Risk::Deny,
                "only Kayra's extension folder can be opened this way",
            );
        }
        return Verdict::allow();
    }

    // Kayra opens the reports it wrote, and nothing else this way.
    if key == "file.open_report" {
        let path = action.target.as_deref().unwrap_or("").to_lowercase();
        if !(path.ends_with(".html") || path.ends_with(".md")) || path.contains("..") {
            return Verdict::new(
                Risk::Deny,
                "only Kayra's own reports can be opened this way",
            );
        }
        return Verdict::allow();
    }

    if (action.domain == "file" || action.domain == "files") && action.get("bulk").is_some() {
        return Verdict::new(Risk::Confirm, "affects many files at once");
    }

    // Guessing is fine for opening a tab and unacceptable for anything that closes or deletes.
    if action.confidence < 0.5
        && ["close", "delete", "kill", "quit"].contains(&action.verb.as_str())
    {
        return Verdict::new(Risk::Confirm, "the target was not confidently identified");
    }

    Verdict::allow()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(domain: &str, verb: &str) -> Action {
        Action::new(domain, verb)
    }

    #[test]
    fn extension_folder_only() {
        let open = |p: &str| classify(&a("kayra", "open_extension_folder").target(p)).risk;
        assert_eq!(
            open(r"C:\Users\me\AppData\Local\Kayra\kayra-bridge"),
            Risk::Allow
        );
        assert_eq!(open(r"C:\Windows"), Risk::Deny);
    }

    #[test]
    fn reports_only() {
        let open = |p: &str| classify(&a("file", "open_report").target(p)).risk;
        assert_eq!(
            open(r"C:\Users\me\Documents\Kayra Reports\x.html"),
            Risk::Allow
        );
        assert_eq!(open(r"C:\Windows\system32\calc.exe"), Risk::Deny);
        assert_eq!(open(r"C:\x\..\evil.html"), Risk::Deny);
    }

    #[test]
    fn browser_rules() {
        let b = |verb: &str| a("browser", verb);
        assert_eq!(classify(&b("tab_switch").target("gmail")).risk, Risk::Allow);
        assert_eq!(
            classify(&b("tab_close").target("youtube")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&b("tab_close").target("youtube").param("all", "true")).risk,
            Risk::Confirm
        );
        assert_eq!(classify(&b("tabs_close_others")).risk, Risk::Confirm);
        assert_eq!(
            classify(&b("tab_open").target("https://example.com")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&b("tab_navigate").target("javascript:alert(1)")).risk,
            Risk::Deny
        );
        assert_eq!(
            classify(&b("tab_open").target("file:///c:/")).risk,
            Risk::Deny
        );
        assert_eq!(
            classify(&b("page_type").param("field", "Password").param("text", "x")).risk,
            Risk::Deny
        );
        assert_eq!(
            classify(&b("page_type").param("field", "Card number")).risk,
            Risk::Deny
        );
        assert_eq!(
            classify(
                &b("page_type")
                    .param("field", "search")
                    .param("submit", "true")
            )
            .risk,
            Risk::Allow
        );
        assert_eq!(
            classify(
                &b("page_type")
                    .param("field", "Type a message")
                    .param("submit", "true")
            )
            .risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&b("page_type").param("field", "Type a message")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&b("page_click").target("Send")).risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&b("page_click").target("Buy now")).risk,
            Risk::Deny
        );
        assert_eq!(classify(&b("page_click").target("Inbox")).risk, Risk::Allow);
    }

    #[test]
    fn ordinary_control_is_allowed() {
        assert_eq!(
            classify(&a("app", "open").target("notepad")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&a("media", "set_volume").param("level", "30")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&a("window", "snap").param("side", "left")).risk,
            Risk::Allow
        );
        assert_eq!(classify(&a("system", "lock")).risk, Risk::Allow);
    }

    #[test]
    fn shutdown_needs_named_computer() {
        let named = a("system", "shutdown").param("power_target", "computer");
        assert_eq!(classify(&named).risk, Risk::Confirm);
        let unnamed = a("system", "shutdown");
        assert_eq!(classify(&unnamed).risk, Risk::Deny);
        let kayra = a("system", "shutdown").param("power_target", "kayra");
        assert_eq!(classify(&kayra).risk, Risk::Deny);
    }

    #[test]
    fn deny_list_wins() {
        assert_eq!(classify(&a("system", "registry_write")).risk, Risk::Deny);
        assert_eq!(classify(&a("system", "power_ambiguous")).risk, Risk::Deny);
    }

    #[test]
    fn risky_and_shopping_clicks() {
        assert_eq!(
            classify(&a("mouse", "click_text").target("Delete account")).risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&a("browser", "page_click").target("Add to Cart")).risk,
            Risk::Deny
        );
        assert_eq!(
            classify(&a("mouse", "click_text").target("Settings")).risk,
            Risk::Allow
        );
        // Word boundaries: "postcard" is not "post".
        assert_eq!(
            classify(&a("mouse", "click_text").target("Postcards")).risk,
            Risk::Allow
        );
    }

    #[test]
    fn low_confidence_close_asks() {
        assert_eq!(
            classify(&a("app", "close").target("chrome").confidence(0.3)).risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&a("app", "open").target("chrome").confidence(0.3)).risk,
            Risk::Allow
        );
    }

    #[test]
    fn only_very_low_brightness_asks() {
        assert_eq!(
            classify(&a("screen", "brightness_set").param("level", "50")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&a("screen", "brightness_set").param("level", "5")).risk,
            Risk::Confirm
        );
        assert_eq!(classify(&a("screen", "brightness_set")).risk, Risk::Confirm);
        assert_eq!(
            classify(&a("screen", "brightness_step").param("delta", "10")).risk,
            Risk::Allow
        );
    }

    #[test]
    fn page_agent_and_sites() {
        let act = |name: &str, op: &str| {
            classify(
                &a("browser", "page_act")
                    .target(name)
                    .param("id", "3")
                    .param("op", op),
            )
            .risk
        };
        assert_eq!(act("Archive", "click"), Risk::Allow);
        assert_eq!(act("Send", "click"), Risk::Confirm);
        assert_eq!(act("Place order", "click"), Risk::Deny);
        assert_eq!(act("I agree to the Terms", "click"), Risk::Deny);
        assert_eq!(
            act("I accept the terms and conditions", "check"),
            Risk::Deny
        );
        assert_eq!(act("Remember me", "check"), Risk::Allow);
        assert_eq!(act("Password", "type"), Risk::Deny);
        assert_eq!(act("Subject", "type"), Risk::Allow);
        assert_eq!(act("Search mail", "press"), Risk::Allow);
        assert_eq!(act("Message", "press"), Risk::Confirm);
        assert_eq!(act("x", "drag"), Risk::Deny);
        assert_eq!(
            classify(&a("browser", "page_click").target("Agree and continue")).risk,
            Risk::Deny
        );

        let b = |verb: &str| a("browser", verb);
        assert_eq!(
            classify(&b("chat_send").target("Ana").param("text", "hi")).risk,
            Risk::Confirm
        );
        assert_eq!(classify(&b("chat_read").target("Ana")).risk, Risk::Allow);
        assert_eq!(
            classify(&b("chat_action").param("op", "mute")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&b("chat_action").param("op", "call")).risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&b("meet_action").param("op", "people")).risk,
            Risk::Allow
        );
        assert_eq!(
            classify(&b("meet_action").param("op", "chat")).risk,
            Risk::Confirm
        );
        assert_eq!(classify(&b("gmail_open").target("bank")).risk, Risk::Allow);
        assert_eq!(
            classify(&b("meet_action").param("op", "share")).risk,
            Risk::Confirm
        );
        assert_eq!(
            classify(&b("meet_action").param("op", "stop_share")).risk,
            Risk::Allow
        );
    }

    #[test]
    fn phrase_boundaries() {
        assert!(has_phrase("Proceed to Checkout", "checkout"));
        assert!(!has_phrase("checkouts", "checkout"));
        assert!(has_phrase("send", "send"));
    }
}
