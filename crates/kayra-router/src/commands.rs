//! Known PC commands, matched by hand-written patterns. No model, no network.

use crate::normalize::{parse_number, strip_article};
use kayra_policy::{Action, PowerTarget, resolve_power_target};

/// Result of matching one cleaned, filler-free utterance.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Action(Action),
    Undo,
    /// Kayra needs the user to say which they meant. The sentence is spoken as is.
    Clarify(String),
    /// A power phrase that named Kayra ("shut down the engine").
    QuitKayra,
}

/// Websites that "open X" treats as sites rather than apps.
const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com"),
    ("google", "https://www.google.com"),
    ("gmail", "https://mail.google.com"),
    ("github", "https://github.com"),
    ("whatsapp", "https://web.whatsapp.com"),
    ("whatsapp web", "https://web.whatsapp.com"),
    ("google calendar", "https://calendar.google.com"),
    ("calendar", "https://calendar.google.com"),
    ("google meet", "https://meet.google.com"),
    ("google drive", "https://drive.google.com"),
    ("drive", "https://drive.google.com"),
    ("chatgpt", "https://chatgpt.com"),
    ("claude", "https://claude.ai"),
    ("linkedin", "https://www.linkedin.com"),
    ("instagram", "https://www.instagram.com"),
    ("twitter", "https://x.com"),
    ("x", "https://x.com"),
    ("reddit", "https://www.reddit.com"),
    ("netflix", "https://www.netflix.com"),
    ("amazon", "https://www.amazon.in"),
    ("wikipedia", "https://www.wikipedia.org"),
    ("stack overflow", "https://stackoverflow.com"),
    ("kaggle", "https://www.kaggle.com"),
];

const CURRENT_WINDOW: &[&str] = &[
    "window",
    "this window",
    "the window",
    "current window",
    "this",
    "it",
    "that",
    "active window",
    "the current window",
    "this app",
    "the app",
];

fn words(text: &str) -> Vec<&str> {
    text.split(' ').filter(|w| !w.is_empty()).collect()
}

/// Strips the first matching prefix (each followed by a space) and returns the rest.
fn after<'a>(text: &'a str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find_map(|p| text.strip_prefix(&format!("{p} ")).map(str::trim))
}

fn site_url(name: &str) -> Option<String> {
    let name = strip_article(name);
    let name = name
        .strip_suffix(" website")
        .or_else(|| name.strip_suffix(" site"))
        .unwrap_or(name);
    if let Some((_, url)) = SITES.iter().find(|(n, _)| *n == name) {
        return Some((*url).to_owned());
    }
    // Something that looks like a domain: one word, a dot, a 2+ letter ending.
    if !name.contains(' ') {
        if let Some((host, tld)) = name.rsplit_once('.') {
            if !host.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()) {
                let url = if name.starts_with("http") {
                    name.to_owned()
                } else {
                    format!("https://{name}")
                };
                return Some(url);
            }
        }
        if name.starts_with("https://") || name.starts_with("http://") {
            return Some(name.to_owned());
        }
    }
    None
}

/// "30 percent", "to 30", "thirty" -> 30. Looks for the first number in the words.
fn first_number(ws: &[&str]) -> Option<u32> {
    (0..ws.len()).find_map(|i| {
        parse_number(&ws[i..])
            .filter(|_| ws[i] != "a" && ws[i] != "an")
            .map(|(n, _)| n)
    })
}

fn percent(ws: &[&str]) -> Option<u32> {
    first_number(ws).map(|n| n.min(100))
}

/// Seconds from "1 minute", "a minute and 30 seconds", "90 seconds", "2 hours", "half an hour".
fn duration_seconds(ws: &[&str]) -> Option<u64> {
    let joined = ws.join(" ");
    if joined.contains("half an hour") || joined.contains("half hour") {
        return Some(1800);
    }
    let mut total = 0u64;
    let mut found = false;
    let mut i = 0;
    while i < ws.len() {
        if let Some((n, used)) = parse_number(&ws[i..]) {
            if let Some(unit) = ws.get(i + used) {
                let mult = match unit.trim_end_matches('s') {
                    "second" | "sec" => Some(1),
                    "minute" | "min" => Some(60),
                    "hour" | "hr" => Some(3600),
                    _ => None,
                };
                if let Some(m) = mult {
                    total += u64::from(n) * m;
                    found = true;
                    i += used + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    found.then_some(total)
}

fn has_any(text: &str, needles: &[&str]) -> bool {
    let padded = format!(" {text} ");
    needles.iter().any(|n| padded.contains(&format!(" {n} ")))
}

/// Matches one cleaned, filler-free utterance against the known commands.
pub fn match_command(text: &str, assistant_alias: &str) -> Option<Command> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    let ws = words(t);

    // ── Undo ──
    if matches!(
        t,
        "undo"
            | "undo that"
            | "undo it"
            | "take that back"
            | "revert that"
            | "undo the last thing"
            | "undo last action"
    ) {
        return Some(Command::Undo);
    }

    // ── Wi-Fi (before power, since "turn off the wifi" starts like a power phrase) ──
    if has_any(t, &["wifi", "wi-fi", "wi fi", "wireless"]) {
        if has_any(t, &["off", "disable", "disconnect"]) {
            return Some(Command::Action(Action::new("system", "wifi_off")));
        }
        if has_any(t, &["on", "enable", "connect"]) {
            return Some(Command::Action(Action::new("system", "wifi_on")));
        }
    }

    // ── Volume ──
    if has_any(t, &["volume", "sound", "audio"])
        || matches!(t, "mute" | "unmute" | "louder" | "quieter")
    {
        if has_any(t, &["unmute"]) {
            return Some(Command::Action(Action::new("media", "unmute")));
        }
        if has_any(t, &["mute"]) {
            return Some(Command::Action(Action::new("media", "mute")));
        }
        let up = has_any(
            t,
            &["up", "increase", "raise", "louder", "higher", "turn up"],
        );
        let down = has_any(
            t,
            &[
                "down",
                "decrease",
                "lower",
                "reduce",
                "quieter",
                "turn down",
            ],
        );
        let has_by = has_any(t, &["by"]);
        if (up || down) && (has_by || first_number(&ws).is_none()) {
            let step = first_number(&ws).unwrap_or(10).min(100) as i32;
            let delta = if down { -step } else { step };
            return Some(Command::Action(
                Action::new("media", "volume_step").param("delta", delta.to_string()),
            ));
        }
        if let Some(level) = percent(&ws) {
            return Some(Command::Action(
                Action::new("media", "set_volume").param("level", level.to_string()),
            ));
        }
        if has_any(t, &["max", "maximum", "full"]) {
            return Some(Command::Action(
                Action::new("media", "set_volume").param("level", "100"),
            ));
        }
        if has_any(t, &["what", "whats", "current", "level"]) {
            return Some(Command::Action(Action::new("info", "volume")));
        }
    }
    if matches!(t, "mute" | "unmute") {
        return Some(Command::Action(Action::new("media", t)));
    }

    // ── Brightness ──
    if has_any(t, &["brightness", "brighter", "dimmer", "dim"]) {
        let up = has_any(t, &["up", "increase", "raise", "brighter", "higher"]);
        let down = has_any(t, &["down", "decrease", "lower", "reduce", "dimmer", "dim"]);
        let has_by = has_any(t, &["by"]);
        if (up || down) && (has_by || first_number(&ws).is_none()) {
            let step = first_number(&ws).unwrap_or(10).min(100) as i32;
            let delta = if down { -step } else { step };
            return Some(Command::Action(
                Action::new("screen", "brightness_step").param("delta", delta.to_string()),
            ));
        }
        if let Some(level) = percent(&ws) {
            return Some(Command::Action(
                Action::new("screen", "brightness_set").param("level", level.to_string()),
            ));
        }
        if has_any(t, &["max", "maximum", "full"]) {
            return Some(Command::Action(
                Action::new("screen", "brightness_set").param("level", "100"),
            ));
        }
    }

    // ── Media keys ──
    match t {
        "play" | "pause" | "resume" | "play music" | "pause music" | "resume music"
        | "play pause" | "pause the music" | "resume the music" | "play the music"
        | "pause media" | "play media" | "pause the video" | "play the video"
        | "resume playback" | "pause playback" => {
            return Some(Command::Action(Action::new("media", "play_pause")));
        }
        "next" | "next track" | "next song" | "skip" | "skip song" | "skip this song"
        | "play next song" | "play the next song" | "skip track" => {
            return Some(Command::Action(Action::new("media", "next")));
        }
        "previous"
        | "previous track"
        | "previous song"
        | "last song"
        | "play previous song"
        | "go back a song"
        | "play the previous song" => {
            return Some(Command::Action(Action::new("media", "previous")));
        }
        _ => {}
    }

    // ── Windows ──
    if let Some(rest) = after(t, &["snap", "move", "put"]) {
        let rest_ws = words(rest);
        let side = if rest_ws.contains(&"left") {
            Some("left")
        } else if rest_ws.contains(&"right") {
            Some("right")
        } else {
            None
        };
        if let Some(side) = side {
            return Some(Command::Action(
                Action::new("window", "snap")
                    .target("current")
                    .param("side", side),
            ));
        }
    }
    if matches!(t, "snap left" | "snap right") {
        let side = &t[5..];
        return Some(Command::Action(
            Action::new("window", "snap")
                .target("current")
                .param("side", side),
        ));
    }
    if matches!(
        t,
        "show desktop"
            | "show the desktop"
            | "minimize all"
            | "minimise all"
            | "minimize everything"
            | "minimize all windows"
            | "minimise all windows"
            | "go to desktop"
            | "hide all windows"
    ) {
        return Some(Command::Action(Action::new("window", "show_desktop")));
    }
    if let Some(rest) = after(t, &["minimize", "minimise"])
        .or_else(|| matches!(t, "minimize" | "minimise").then_some(""))
    {
        if rest.is_empty() || CURRENT_WINDOW.contains(&rest) {
            return Some(Command::Action(
                Action::new("window", "minimize").target("current"),
            ));
        }
    }
    if let Some(rest) = after(t, &["maximize", "maximise", "full screen"])
        .or_else(|| matches!(t, "maximize" | "maximise").then_some(""))
    {
        if rest.is_empty() || CURRENT_WINDOW.contains(&rest) {
            return Some(Command::Action(
                Action::new("window", "maximize").target("current"),
            ));
        }
    }
    if matches!(
        t,
        "restore window" | "restore the window" | "restore this window" | "unmaximize" | "restore"
    ) {
        return Some(Command::Action(
            Action::new("window", "restore").target("current"),
        ));
    }

    // ── Screenshot ──
    if has_any(
        t,
        &["screenshot", "screen shot", "screengrab", "print screen"],
    ) || matches!(
        t,
        "capture the screen" | "capture screen" | "capture my screen"
    ) {
        return Some(Command::Action(Action::new("screen", "screenshot")));
    }

    // ── Timers ──
    if has_any(t, &["timer", "remind me in", "countdown"]) {
        if has_any(t, &["cancel", "stop", "delete", "remove", "clear"]) {
            return Some(Command::Action(Action::new("timer", "cancel")));
        }
        if has_any(
            t,
            &[
                "how much time",
                "how long",
                "time left",
                "remaining",
                "status",
            ],
        ) {
            return Some(Command::Action(Action::new("timer", "status")));
        }
        if let Some(secs) = duration_seconds(&ws) {
            if secs == 0 {
                return Some(Command::Clarify("How long should the timer be?".into()));
            }
            return Some(Command::Action(
                Action::new("timer", "set").param("seconds", secs.to_string()),
            ));
        }
        return Some(Command::Clarify("How long should the timer be?".into()));
    }

    // ── Information ──
    if has_any(t, &["battery", "charge", "charging"]) && !has_any(t, &["saver"]) {
        return Some(Command::Action(Action::new("info", "battery")));
    }
    if matches!(
        t,
        "time"
            | "whats the time"
            | "what time is it"
            | "tell me the time"
            | "current time"
            | "the time"
            | "what is the time"
    ) {
        return Some(Command::Action(Action::new("info", "time")));
    }
    if matches!(
        t,
        "date"
            | "whats the date"
            | "what is the date"
            | "todays date"
            | "what day is it"
            | "what is today"
            | "whats today"
            | "tell me the date"
            | "what is todays date"
            | "whats todays date"
    ) {
        return Some(Command::Action(Action::new("info", "date")));
    }
    if has_any(
        t,
        &[
            "cpu",
            "ram",
            "memory usage",
            "system info",
            "system information",
            "system status",
            "pc status",
            "computer status",
            "uptime",
        ],
    ) && !has_any(t, &["clear", "free up", "clean"])
    {
        return Some(Command::Action(Action::new("info", "system")));
    }

    // ── Lock ──
    if matches!(
        t,
        "lock"
            | "lock screen"
            | "lock the screen"
            | "lock my screen"
            | "lock computer"
            | "lock the computer"
            | "lock my computer"
            | "lock pc"
            | "lock the pc"
            | "lock my pc"
            | "lock my laptop"
            | "lock the laptop"
    ) {
        return Some(Command::Action(Action::new("system", "lock")));
    }

    // ── Power. The computer must be named; Kayra-named phrases quit Kayra; anything else asks. ──
    let power_verb = if let Some(rest) = after(
        t,
        &[
            "shut down",
            "shutdown",
            "turn off",
            "power off",
            "switch off",
        ],
    ) {
        Some(("shutdown", rest))
    } else if let Some(rest) = after(t, &["restart", "reboot"]) {
        Some(("restart", rest))
    } else if let Some(rest) = after(
        t,
        &[
            "sign out of",
            "log out of",
            "log off",
            "sign out",
            "log out",
            "logoff",
        ],
    ) {
        Some(("sign_out", rest))
    } else if let Some(rest) = after(t, &["sleep", "put"])
        .filter(|r| r.contains("sleep") || r.contains("computer") || r.contains("pc"))
    {
        // "put the computer to sleep", "sleep the pc"
        if t.starts_with("put") && !t.contains("sleep") {
            None
        } else {
            Some(("sleep", rest))
        }
    } else if matches!(t, "restart" | "reboot") {
        Some(("restart", ""))
    } else if matches!(t, "sign out" | "log out" | "log off") {
        Some(("sign_out", "computer"))
    } else {
        None
    };
    if let Some((verb, rest)) = power_verb {
        // Sign-out names no machine but cannot mean Kayra; treat it as the computer.
        let target = if verb == "sign_out"
            && resolve_power_target(rest, assistant_alias) == PowerTarget::Ambiguous
        {
            PowerTarget::Computer
        } else {
            resolve_power_target(rest, assistant_alias)
        };
        return Some(match target {
            PowerTarget::Computer => Command::Action(
                Action::new("system", verb)
                    .target("computer")
                    .param("power_target", "computer"),
            ),
            PowerTarget::Kayra => {
                if verb == "shutdown" {
                    Command::QuitKayra
                } else {
                    Command::Clarify(
                        "I can't do that to myself yet. Say exit if you want me to close.".into(),
                    )
                }
            }
            PowerTarget::Ambiguous => {
                let what = match verb {
                    "restart" => "restart",
                    "sleep" => "put to sleep",
                    _ => "shut down",
                };
                if verb == "shutdown" {
                    Command::Clarify(
                        "Do you want me to close Kayra, or shut down your computer?".into(),
                    )
                } else {
                    Command::Clarify(format!(
                        "Should I {what} your computer? Say \"{what} my computer\" to be sure."
                    ))
                }
            }
        });
    }

    // ── Keyboard basics ──
    match t {
        "copy" | "copy that" | "copy this" | "copy it" => {
            return Some(Command::Action(
                Action::new("keyboard", "hotkey").param("keys", "ctrl+c"),
            ));
        }
        "paste" | "paste it" | "paste that" | "paste here" => {
            return Some(Command::Action(
                Action::new("keyboard", "hotkey").param("keys", "ctrl+v"),
            ));
        }
        "select all" | "select everything" => {
            return Some(Command::Action(
                Action::new("keyboard", "hotkey").param("keys", "ctrl+a"),
            ));
        }
        "press enter" | "hit enter" | "enter" => {
            return Some(Command::Action(
                Action::new("keyboard", "hotkey").param("keys", "enter"),
            ));
        }
        _ => {}
    }
    if let Some(rest) = after(t, &["type"]) {
        if !rest.is_empty() {
            return Some(Command::Action(
                Action::new("keyboard", "type").param("text", rest),
            ));
        }
    }

    // ── Close ──
    if let Some(rest) = after(t, &["close", "quit", "exit"]) {
        let rest_clean = rest;
        if matches!(
            rest_clean,
            "all windows" | "all the windows" | "everything" | "all apps" | "all programs"
        ) {
            return Some(Command::Action(Action::new("window", "close_all")));
        }
        if CURRENT_WINDOW.contains(&rest_clean) {
            return Some(Command::Action(
                Action::new("window", "close").target("current"),
            ));
        }
        if has_any(rest_clean, &["tab", "tabs"]) {
            return None; // Browser tabs: Chrome bridge (milestone 5) or the brain.
        }
        let name = strip_article(rest_clean);
        if !name.is_empty() {
            return Some(Command::Action(Action::new("app", "close").target(name)));
        }
    }

    // ── Open ──
    if let Some(rest) = after(
        t,
        &[
            "open",
            "launch",
            "start",
            "run",
            "go to",
            "visit",
            "browse to",
            "navigate to",
            "show me",
        ],
    ) {
        if rest.is_empty() {
            return None;
        }
        if let Some(url) = site_url(rest) {
            return Some(Command::Action(
                Action::new("browser", "open_site")
                    .target(url)
                    .param("name", strip_article(rest)),
            ));
        }
        // "go to", "visit" and "show me" only mean a website or folder.
        if t.starts_with("go to")
            || t.starts_with("visit")
            || t.starts_with("show me")
            || t.starts_with("browse")
            || t.starts_with("navigate")
        {
            return None;
        }
        let name = strip_article(rest);
        let name = name
            .strip_suffix(" app")
            .or_else(|| name.strip_suffix(" application"))
            .unwrap_or(name);
        return Some(Command::Action(Action::new("app", "open").target(name)));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn action(text: &str) -> Action {
        match match_command(text, "kayra") {
            Some(Command::Action(a)) => a,
            other => panic!("{text:?} gave {other:?}"),
        }
    }

    #[test]
    fn milestone_one_commands() {
        assert_eq!(
            action("open notepad"),
            Action::new("app", "open").target("notepad")
        );
        assert_eq!(
            action("close notepad"),
            Action::new("app", "close").target("notepad")
        );
        assert_eq!(action("open youtube").key(), "browser.open_site");
        assert_eq!(
            action("open youtube").target.as_deref(),
            Some("https://www.youtube.com")
        );
        assert_eq!(
            action("set volume to 30 percent"),
            Action::new("media", "set_volume").param("level", "30")
        );
        assert_eq!(
            action("set brightness to 50 percent"),
            Action::new("screen", "brightness_set").param("level", "50")
        );
        assert_eq!(
            action("snap left"),
            Action::new("window", "snap")
                .target("current")
                .param("side", "left")
        );
        assert_eq!(action("take a screenshot").key(), "screen.screenshot");
        assert_eq!(
            action("set a timer for 1 minute"),
            Action::new("timer", "set").param("seconds", "60")
        );
        assert_eq!(action("battery status").key(), "info.battery");
    }

    #[test]
    fn volume_forms() {
        assert_eq!(action("volume up").get("delta"), Some("10"));
        assert_eq!(
            action("turn the volume down by 20").get("delta"),
            Some("-20")
        );
        assert_eq!(
            action("set the volume to thirty five").get("level"),
            Some("35")
        );
        assert_eq!(action("mute").key(), "media.mute");
        assert_eq!(action("unmute the sound").key(), "media.unmute");
    }

    #[test]
    fn timers() {
        assert_eq!(
            action("set a timer for a minute and 30 seconds").get("seconds"),
            Some("90")
        );
        assert_eq!(action("timer for 2 hours").get("seconds"), Some("7200"));
        assert_eq!(action("cancel the timer").key(), "timer.cancel");
    }

    #[test]
    fn power_needs_the_computer() {
        let a = action("shut down my computer");
        assert_eq!(a.key(), "system.shutdown");
        assert_eq!(a.get("power_target"), Some("computer"));
        assert_eq!(
            match_command("shut down the engine", "kayra"),
            Some(Command::QuitKayra)
        );
        assert!(matches!(
            match_command("restart", "kayra"),
            Some(Command::Clarify(_))
        ));
        assert!(matches!(
            match_command("shutdown the car", "kayra"),
            Some(Command::Clarify(_))
        ));
        assert_eq!(action("restart the pc").key(), "system.restart");
        assert_eq!(action("put the computer to sleep").key(), "system.sleep");
        assert_eq!(action("sign out").key(), "system.sign_out");
    }

    #[test]
    fn wifi_is_not_power() {
        assert_eq!(action("turn off the wifi").key(), "system.wifi_off");
        assert_eq!(action("turn on wi-fi").key(), "system.wifi_on");
    }

    #[test]
    fn close_forms() {
        assert_eq!(action("close this window").key(), "window.close");
        assert_eq!(action("close all windows").key(), "window.close_all");
        assert_eq!(match_command("close this tab", "kayra"), None);
    }

    #[test]
    fn sites_and_domains() {
        assert_eq!(
            action("go to github.com").target.as_deref(),
            Some("https://github.com")
        );
        assert_eq!(
            action("open the youtube website").target.as_deref(),
            Some("https://www.youtube.com")
        );
        assert_eq!(match_command("go to the kitchen", "kayra"), None);
    }

    #[test]
    fn unknown_is_none() {
        assert_eq!(
            match_command("tell me a fun fact about space", "kayra"),
            None
        );
        assert_eq!(
            match_command("what is the capital of france", "kayra"),
            None
        );
    }

    #[test]
    fn undo() {
        assert_eq!(match_command("undo", "kayra"), Some(Command::Undo));
        assert_eq!(match_command("undo that", "kayra"), Some(Command::Undo));
    }
}
