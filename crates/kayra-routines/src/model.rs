//! The routines file format.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The whole `routines.toml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RoutineFile {
    #[serde(default, rename = "routine")]
    pub routines: Vec<Routine>,
}

/// One routine: when it runs and what it does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Delete the routine after it runs once ("when this download finishes, shut down").
    #[serde(default)]
    pub once: bool,
    pub trigger: Trigger,
    pub steps: Vec<Step>,
    /// Fingerprints of the risky actions you approved when the routine was saved. Those run
    /// without asking again; any other risky step still asks when the routine runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approved: Vec<String>,
    /// When it was saved (local time, for the Routines page).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created: String,
}

fn yes() -> bool {
    true
}

/// What starts a routine. Every trigger fires on a change (an edge), never repeatedly while
/// a condition stays true.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trigger {
    /// At a local time: every day, on some `days` ("mon".."sun"), or on one `date`
    /// (YYYY-MM-DD).
    Time {
        at: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        days: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<String>,
    },
    /// When an app starts (it was not running, now it is).
    AppOpened { app: String },
    /// When an app closes (it was running, now it isn't).
    AppClosed { app: String },
    /// When the downloads in your Downloads folder have finished (no partial files for 15
    /// seconds after there were some).
    DownloadFinished {},
    /// When the battery drops below `percent` while not charging.
    BatteryBelow { percent: u8 },
    /// When the PC joins the Wi-Fi network `ssid`.
    WifiJoined { ssid: String },
    /// When Kayra starts (at sign-in, once it starts with Windows).
    Startup {},
    /// When you say `phrase` ("good morning", "start work mode"). Any routine can also be
    /// run with "run <name>".
    Phrase { phrase: String },
}

/// One thing a routine does. Steps run in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Step {
    /// A Kayra tool call, exactly as the brain would make it (`kayra-core/src/tools.rs`).
    Action {
        tool: String,
        #[serde(default)]
        args: Value,
    },
    /// A sentence run as if you had typed it ("set volume to 20%"). Handy in a hand-written
    /// file; known commands run locally, anything else goes to the brain.
    Command { text: String },
    /// A question for the brain at run time ("what's the weather in Pune?").
    Ask { text: String },
    /// Something Kayra says.
    Say { text: String },
    /// A pause, at most an hour.
    Wait { seconds: u64 },
}

pub const MAX_STEPS: usize = 20;
pub const MAX_WAIT_SECONDS: u64 = 3600;
pub const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// "07:30" -> (7, 30).
pub fn parse_hhmm(text: &str) -> Option<(u32, u32)> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// A day name ("Monday", "mon", "MON") -> "mon".
pub fn day_key(text: &str) -> Option<&'static str> {
    let t = text.trim().to_lowercase();
    DAYS.iter().copied().find(|d| t.starts_with(d))
}

impl Trigger {
    /// Checks the trigger's fields and normalises day names.
    pub fn validated(self) -> Result<Self, String> {
        match self {
            Trigger::Time { at, days, date } => {
                if parse_hhmm(&at).is_none() {
                    return Err(format!("time '{at}' must be HH:MM in 24-hour time"));
                }
                let mut keys = Vec::new();
                for d in &days {
                    let key = day_key(d).ok_or_else(|| format!("'{d}' is not a day"))?;
                    if !keys.contains(&key.to_owned()) {
                        keys.push(key.to_owned());
                    }
                }
                if let Some(d) = &date
                    && chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err()
                {
                    return Err(format!("date '{d}' must be YYYY-MM-DD"));
                }
                Ok(Trigger::Time {
                    at,
                    days: keys,
                    date,
                })
            }
            Trigger::AppOpened { app } | Trigger::AppClosed { app } if app.trim().is_empty() => {
                Err("the trigger needs an app name".into())
            }
            Trigger::BatteryBelow { percent } if !(1..=99).contains(&percent) => {
                Err("the battery level must be between 1 and 99".into())
            }
            Trigger::WifiJoined { ssid } if ssid.trim().is_empty() => {
                Err("the trigger needs a Wi-Fi network name".into())
            }
            Trigger::Phrase { phrase } if phrase.trim().len() < 3 => {
                Err("the phrase is too short".into())
            }
            other => Ok(other),
        }
    }

    /// "every weekday at 09:00", "when Photoshop closes", for replies and the Routines page.
    pub fn describe(&self) -> String {
        match self {
            Trigger::Time { at, days, date } => {
                if let Some(d) = date {
                    return format!("on {d} at {at}");
                }
                let weekdays = ["mon", "tue", "wed", "thu", "fri"];
                let when = if days.is_empty() || days.len() == 7 {
                    "every day".to_owned()
                } else if days.len() == 5 && weekdays.iter().all(|d| days.iter().any(|x| x == d)) {
                    "every weekday".to_owned()
                } else if days.len() == 2 && days.iter().all(|d| d == "sat" || d == "sun") {
                    "every weekend".to_owned()
                } else {
                    format!("every {}", days.join(", "))
                };
                format!("{when} at {at}")
            }
            Trigger::AppOpened { app } => format!("when {app} opens"),
            Trigger::AppClosed { app } => format!("when {app} closes"),
            Trigger::DownloadFinished {} => "when the downloads finish".into(),
            Trigger::BatteryBelow { percent } => {
                format!("when the battery drops below {percent} percent")
            }
            Trigger::WifiJoined { ssid } => format!("when you join the {ssid} Wi-Fi"),
            Trigger::Startup {} => "when Kayra starts".into(),
            Trigger::Phrase { phrase } => format!("when you say \"{phrase}\""),
        }
    }
}

impl Step {
    pub fn validated(self) -> Result<Self, String> {
        match &self {
            Step::Action { tool, .. } if tool.trim().is_empty() => {
                Err("an action step needs a tool".into())
            }
            Step::Command { text } | Step::Ask { text } | Step::Say { text }
                if text.trim().is_empty() =>
            {
                Err("a step has no text".into())
            }
            Step::Wait { seconds } if *seconds > MAX_WAIT_SECONDS => {
                Err("a wait can be at most an hour".into())
            }
            _ => Ok(self),
        }
    }

    /// A short description, for the Routines page.
    pub fn describe(&self) -> String {
        match self {
            Step::Action { tool, args } => {
                let detail: Vec<String> = args
                    .as_object()
                    .map(|o| {
                        o.values()
                            .map(|v| v.as_str().map(str::to_owned).unwrap_or(v.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                if detail.is_empty() {
                    tool.replace('_', " ")
                } else {
                    format!("{} {}", tool.replace('_', " "), detail.join(" "))
                }
            }
            Step::Command { text } => text.clone(),
            Step::Ask { text } => format!("ask \"{text}\""),
            Step::Say { text } => format!("say \"{text}\""),
            Step::Wait { seconds } => format!("wait {seconds} seconds"),
        }
    }
}

impl Routine {
    /// Checks the whole routine. Day names are normalised.
    pub fn validated(mut self) -> Result<Self, String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.chars().count() > 60 {
            return Err("a routine needs a name of 1 to 60 characters".into());
        }
        if self.steps.is_empty() || self.steps.len() > MAX_STEPS {
            return Err(format!("a routine needs 1 to {MAX_STEPS} steps"));
        }
        self.trigger = self.trigger.validated()?;
        self.steps = self
            .steps
            .into_iter()
            .map(Step::validated)
            .collect::<Result<_, _>>()?;
        Ok(self)
    }

    /// "every weekday at 09:00: open app outlook, then say "Good morning"".
    pub fn describe(&self) -> String {
        let steps: Vec<String> = self.steps.iter().map(Step::describe).collect();
        format!("{}: {}", self.trigger.describe(), steps.join(", then "))
    }

    /// A stable key for the trigger, so the engine resets its state when a routine's trigger
    /// is edited.
    pub fn trigger_key(&self) -> String {
        format!(
            "{}|{}",
            self.name.to_lowercase(),
            serde_json::to_string(&self.trigger).unwrap_or_default()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SAMPLE: &str = r#"
[[routine]]
name = "Morning"
trigger = { kind = "time", at = "07:30", days = ["Monday", "tue", "wed", "thu", "fri"] }

[[routine.steps]]
kind = "action"
tool = "set_volume"
args = { level = 20 }

[[routine.steps]]
kind = "say"
text = "Good morning"

[[routine]]
name = "Shut down after the download"
once = true
trigger = { kind = "download_finished" }
approved = ["system.shutdown|computer|power_target=computer"]
steps = [{ kind = "action", tool = "power", args = { command = "shutdown" } }]
"#;

    #[test]
    fn reads_the_documented_format() {
        let file: RoutineFile = toml::from_str(SAMPLE).unwrap();
        assert_eq!(file.routines.len(), 2);
        let morning = file.routines[0].clone().validated().unwrap();
        assert!(morning.enabled && !morning.once);
        assert_eq!(
            morning.trigger,
            Trigger::Time {
                at: "07:30".into(),
                days: vec![
                    "mon".into(),
                    "tue".into(),
                    "wed".into(),
                    "thu".into(),
                    "fri".into()
                ],
                date: None
            }
        );
        assert_eq!(
            morning.describe(),
            "every weekday at 07:30: set volume 20, then say \"Good morning\""
        );
        assert_eq!(
            morning.steps[0],
            Step::Action {
                tool: "set_volume".into(),
                args: json!({ "level": 20 })
            }
        );
        assert!(file.routines[1].once);
        // And it writes back out as TOML that reads the same.
        let text = toml::to_string(&file).unwrap();
        let again: RoutineFile = toml::from_str(&text).unwrap();
        assert_eq!(again, file);
    }

    #[test]
    fn validation_explains_mistakes() {
        let mut r: Routine = toml::from_str::<RoutineFile>(SAMPLE).unwrap().routines[0].clone();
        r.trigger = Trigger::Time {
            at: "25:00".into(),
            days: vec![],
            date: None,
        };
        assert!(r.clone().validated().unwrap_err().contains("HH:MM"));
        r.trigger = Trigger::BatteryBelow { percent: 0 };
        assert!(r.clone().validated().is_err());
        r.trigger = Trigger::Startup {};
        r.steps = vec![Step::Wait { seconds: 99_999 }];
        assert!(r.clone().validated().unwrap_err().contains("hour"));
        r.steps = vec![];
        assert!(r.clone().validated().is_err());
        r.steps = vec![Step::Say { text: "hi".into() }];
        r.name = "  ".into();
        assert!(r.validated().is_err());
    }

    #[test]
    fn descriptions() {
        let t = |days: &[&str]| Trigger::Time {
            at: "09:00".into(),
            days: days.iter().map(|d| (*d).to_owned()).collect(),
            date: None,
        };
        assert_eq!(t(&[]).describe(), "every day at 09:00");
        assert_eq!(t(&["sat", "sun"]).describe(), "every weekend at 09:00");
        assert_eq!(t(&["mon", "wed"]).describe(), "every mon, wed at 09:00");
        assert_eq!(
            Trigger::AppClosed {
                app: "Photoshop".into()
            }
            .describe(),
            "when Photoshop closes"
        );
    }
}
