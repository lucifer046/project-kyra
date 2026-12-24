//! Proactive suggestions: Kayra occasionally speaks first, when it has something worth
//! hearing, and otherwise stays quiet.
//!
//! The decision to speak is plain arithmetic over signals Kayra already has, never a call to
//! the brain: a cloud round-trip every 30 seconds to ask "should I say something?" would cost
//! money and battery forever, and a rule you can read is a rule you can trust. The brain does
//! get involved the moment you say yes: every suggestion is an offer ("want me to read
//! them?"), and your yes runs the offered request through the normal path, with the brain and
//! the safety gate. Suggestions never act on their own.
//!
//! Each look (every [`TICK`]):
//!
//! ```text
//! signals (clock, battery, presence, new notifications, your usual apps)
//!   -> is it a safe moment?   Kayra idle, you haven't spoken for 90 s, someone at the PC,
//!                             Windows not in Focus / presentation / full screen, not quiet hours
//!   -> is there budget?       at most `max_per_day`, 20 minutes between any two
//!   -> the first candidate whose own cooldown has passed:
//!        battery   below `battery_percent` and not charging       (once per discharge)
//!        messages  new notifications since the last mention         (every 45 min at most)
//!        break     `break_minutes` of activity with no 5-minute pause (then the clock restarts)
//!        habit     an app you opened on 3+ of the last 14 days within half an hour of now
//!   -> never the same sentence twice in 6 hours
//! ```
//!
//! A "no" to a suggestion doubles that kind's cooldown (up to 8 times) until Kayra restarts.
//! "Stop suggestions" turns them off until Kayra restarts; `[suggestions] enabled = false`
//! turns them off for good.

use crate::{Core, State};
use chrono::{Duration, NaiveDateTime, NaiveTime, Timelike};
use kayra_hands::Presence;
use kayra_policy::{Action, ActionResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// How often the proactive loop looks.
pub const TICK: std::time::Duration = std::time::Duration::from_secs(30);

/// `[suggestions]` in config.toml.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SuggestionSettings {
    pub enabled: bool,
    /// The most suggestions in one day.
    pub max_per_day: u32,
    /// No suggestions between these times (24-hour "HH:MM").
    pub quiet_from: String,
    pub quiet_until: String,
    /// Mention the battery below this level while not charging (0 turns it off).
    pub battery_percent: u8,
    /// Suggest a break after this many minutes of activity without a pause (0 turns it off).
    pub break_minutes: u32,
    /// Mention new notifications (needs notification access, given the first time you ask
    /// "what did I miss").
    pub messages: bool,
    /// Offer to open an app you usually open around this time.
    pub habits: bool,
}

impl Default for SuggestionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_per_day: 6,
            quiet_from: "22:30".into(),
            quiet_until: "08:00".into(),
            battery_percent: 15,
            break_minutes: 90,
            messages: true,
            habits: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Battery,
    Messages,
    Break,
    Habit,
}

impl Kind {
    fn cooldown(self) -> Duration {
        match self {
            Kind::Battery => Duration::minutes(180),
            Kind::Messages => Duration::minutes(45),
            Kind::Break => Duration::minutes(90),
            Kind::Habit => Duration::hours(20),
        }
    }
}

/// What Kayra knows at one look. Gathered by the core; `None` means unknown.
#[derive(Debug, Clone, Default)]
pub struct Signals {
    pub battery: Option<(u8, bool)>,
    pub presence: Presence,
    /// New notifications per app, not mentioned before: ("WhatsApp", 2).
    pub messages: Option<String>,
    pub message_count: usize,
    /// An app you usually open around now and haven't opened today.
    pub habit: Option<String>,
    /// Kayra is busy (thinking, speaking, asleep, or waiting for a yes).
    pub kayra_busy: bool,
    /// Seconds since you last said or typed something to Kayra.
    pub since_you_spoke: Option<u64>,
}

/// One thing to say, and what your yes would ask for.
#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub kind: Kind,
    pub text: String,
    /// Run as if you had said it, when you answer yes.
    pub follow_up: Option<String>,
}

/// The decision state. Pure: the core feeds it signals and the time.
#[derive(Debug, Default)]
pub struct Engine {
    /// "Stop suggestions" for this run.
    pub off_for_session: bool,
    last_spoken: Option<NaiveDateTime>,
    last_kind: HashMap<Kind, NaiveDateTime>,
    penalty: HashMap<Kind, u32>,
    said: HashMap<String, NaiveDateTime>,
    today: Option<chrono::NaiveDate>,
    today_count: u32,
    /// When the current stretch of activity began.
    active_since: Option<NaiveDateTime>,
    /// The battery was mentioned during this discharge.
    battery_told: bool,
}

const QUIET_AFTER_YOU_SPOKE: u64 = 90;
const AWAY_SECS: u64 = 300;
const BETWEEN_ANY_TWO: i64 = 20;
const SAME_WORDS: i64 = 6 * 60;

fn parse_time(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

/// True inside the quiet hours (which may cross midnight).
pub fn quiet(settings: &SuggestionSettings, now: NaiveTime) -> bool {
    let (Some(from), Some(until)) = (
        parse_time(&settings.quiet_from),
        parse_time(&settings.quiet_until),
    ) else {
        return false;
    };
    if from <= until {
        now >= from && now < until
    } else {
        now >= from || now < until
    }
}

impl Engine {
    /// You said no to a suggestion of this kind: wait longer before the next one.
    pub fn declined(&mut self, kind: Kind) {
        let p = self.penalty.entry(kind).or_insert(1);
        *p = (*p * 2).min(8);
    }

    fn cooldown_passed(&self, kind: Kind, now: NaiveDateTime) -> bool {
        let wait = kind.cooldown() * self.penalty.get(&kind).copied().unwrap_or(1) as i32;
        self.last_kind.get(&kind).is_none_or(|at| now - *at >= wait)
    }

    /// One look. Returns what to say, if anything.
    pub fn tick(
        &mut self,
        settings: &SuggestionSettings,
        signals: &Signals,
        now: NaiveDateTime,
    ) -> Option<Suggestion> {
        // Activity stretch for breaks: a 5-minute pause counts as a break.
        match signals.presence.idle_secs {
            Some(idle) if idle >= AWAY_SECS => self.active_since = None,
            Some(_) => {
                self.active_since.get_or_insert(now);
            }
            None => {}
        }
        // The battery re-arms once it charges or climbs back.
        if let Some((level, charging)) = signals.battery
            && (charging || level > settings.battery_percent.saturating_add(5))
        {
            self.battery_told = false;
        }

        if !settings.enabled || self.off_for_session || signals.kayra_busy {
            return None;
        }
        if signals
            .since_you_spoke
            .is_some_and(|s| s < QUIET_AFTER_YOU_SPOKE)
        {
            return None;
        }
        if signals.presence.busy == Some(true)
            || signals.presence.idle_secs.is_some_and(|s| s >= AWAY_SECS)
        {
            return None;
        }
        if quiet(settings, now.time()) {
            return None;
        }
        if self.today != Some(now.date()) {
            self.today = Some(now.date());
            self.today_count = 0;
            self.penalty.clear();
        }
        if self.today_count >= settings.max_per_day {
            return None;
        }
        if self
            .last_spoken
            .is_some_and(|at| now - at < Duration::minutes(BETWEEN_ANY_TWO))
        {
            return None;
        }

        let candidate = self.candidate(settings, signals, now)?;
        if self
            .said
            .get(&candidate.text)
            .is_some_and(|at| now - *at < Duration::minutes(SAME_WORDS))
        {
            return None;
        }
        self.said
            .retain(|_, at| now - *at < Duration::minutes(SAME_WORDS));
        self.said.insert(candidate.text.clone(), now);
        self.last_spoken = Some(now);
        self.last_kind.insert(candidate.kind, now);
        self.today_count += 1;
        match candidate.kind {
            Kind::Battery => self.battery_told = true,
            Kind::Break => self.active_since = Some(now),
            _ => {}
        }
        Some(candidate)
    }

    fn candidate(
        &self,
        settings: &SuggestionSettings,
        signals: &Signals,
        now: NaiveDateTime,
    ) -> Option<Suggestion> {
        if let Some((level, false)) = signals.battery
            && settings.battery_percent > 0
            && level <= settings.battery_percent
            && !self.battery_told
            && self.cooldown_passed(Kind::Battery, now)
        {
            return Some(Suggestion {
                kind: Kind::Battery,
                text: format!(
                    "Your battery is at {level} percent and not charging. Want me to lower the screen brightness?"
                ),
                follow_up: Some("brightness down".into()),
            });
        }
        if settings.messages
            && let Some(apps) = &signals.messages
            && signals.message_count > 0
            && self.cooldown_passed(Kind::Messages, now)
        {
            let n = signals.message_count;
            return Some(Suggestion {
                kind: Kind::Messages,
                text: format!(
                    "You have {n} new notification{}, {apps}. Want me to read {}?",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "it" } else { "them" }
                ),
                follow_up: Some("what did I miss".into()),
            });
        }
        if settings.break_minutes > 0
            && let Some(since) = self.active_since
            && now - since >= Duration::minutes(settings.break_minutes as i64)
            && self.cooldown_passed(Kind::Break, now)
        {
            let minutes = (now - since).num_minutes();
            let spoken = if minutes >= 120 {
                format!("over {} hours", minutes / 60)
            } else {
                format!("{minutes} minutes")
            };
            return Some(Suggestion {
                kind: Kind::Break,
                text: format!(
                    "You've been at it for {spoken} without a pause. A short break might help. Want a reminder in five minutes to get back?"
                ),
                follow_up: Some("set a timer for 5 minutes".into()),
            });
        }
        if settings.habits
            && let Some(app) = &signals.habit
            && self.cooldown_passed(Kind::Habit, now)
        {
            let hour = now.hour();
            let part = if hour < 12 {
                "in the morning"
            } else if hour < 17 {
                "around this time"
            } else {
                "in the evening"
            };
            return Some(Suggestion {
                kind: Kind::Habit,
                text: format!("You usually open {app} {part}. Want me to open it?"),
                follow_up: Some(format!("open {app}")),
            });
        }
        None
    }
}

/// A suggestion waiting for your yes.
#[derive(Debug, Clone)]
pub(crate) struct Offer {
    pub kind: Kind,
    pub follow_up: String,
    pub at: std::time::Instant,
}

/// How long a suggestion's "want me to...?" stays answerable.
pub(crate) const OFFER_SECONDS: u64 = 120;

/// Looks every [`TICK`] and speaks when the engine says so. Runs until Kayra exits.
pub async fn proactive_loop(core: Arc<Core>) {
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        core.proactive_tick(chrono::Local::now().naive_local())
            .await;
    }
}

impl Core {
    /// One look: gathers the signals, asks the engine, and says what it returns.
    pub async fn proactive_tick(&self, now: NaiveDateTime) -> Option<Suggestion> {
        let settings = self.suggestions.clone();
        if !settings.enabled || self.proactive.lock().expect("proactive").off_for_session {
            return None;
        }
        let hands = self.hands.clone();
        let want_messages = settings.messages;
        let (battery, presence) = tokio::task::spawn_blocking(move || {
            let needs = kayra_routines::Needs {
                battery: true,
                ..Default::default()
            };
            (hands.sense(&needs).battery, hands.presence())
        })
        .await
        .unwrap_or_default();
        let fresh = if want_messages {
            let me = self.me.get().and_then(std::sync::Weak::upgrade);
            match me {
                Some(core) => tokio::task::spawn_blocking(move || core.unmentioned_notifications())
                    .await
                    .ok()
                    .flatten(),
                None => self.unmentioned_notifications(),
            }
        } else {
            None
        };
        {
            let mut offer = self.offer.lock().expect("offer");
            if offer
                .as_ref()
                .is_some_and(|o| o.at.elapsed().as_secs() > OFFER_SECONDS)
            {
                *offer = None;
            }
        }
        let kayra_busy = self.state() != State::Idle
            || self
                .inner
                .lock()
                .expect("core")
                .confirmations
                .peek()
                .is_some()
            || self.offer.lock().expect("offer").is_some();
        let signals = Signals {
            battery,
            presence,
            messages: fresh
                .as_ref()
                .filter(|f| !f.is_empty())
                .map(|f| crate::inbox::by_app(f)),
            message_count: fresh.as_ref().map_or(0, Vec::len),
            habit: if settings.habits {
                self.usual_app(now)
            } else {
                None
            },
            kayra_busy,
            since_you_spoke: self
                .last_heard
                .lock()
                .expect("last heard")
                .map(|t| t.elapsed().as_secs()),
        };
        let suggestion = self
            .proactive
            .lock()
            .expect("proactive")
            .tick(&settings, &signals, now)?;
        if suggestion.kind == Kind::Messages
            && let Some(list) = &fresh
        {
            self.mark_mentioned(list);
        }
        if let Some(follow_up) = &suggestion.follow_up {
            *self.offer.lock().expect("offer") = Some(Offer {
                kind: suggestion.kind,
                follow_up: follow_up.clone(),
                at: std::time::Instant::now(),
            });
        }
        tracing::info!(kind = ?suggestion.kind, "suggestion");
        self.announce(&suggestion.text);
        Some(suggestion)
    }

    /// An app from the audit log that you usually open around now (see [`habit`]).
    fn usual_app(&self, now: NaiveDateTime) -> Option<String> {
        let rows = self.store.lock().expect("store").recent_audit(1000).ok()?;
        let opens: Vec<(NaiveDateTime, String)> = rows
            .iter()
            .filter(|r| r.outcome == "Ok" && r.action.starts_with("app.open \""))
            .filter_map(|r| {
                let app = r
                    .action
                    .trim_start_matches("app.open \"")
                    .trim_end_matches('"')
                    .to_owned();
                let at = chrono::DateTime::from_timestamp(r.at_unix, 0)?
                    .with_timezone(&chrono::Local)
                    .naive_local();
                Some((at, app))
            })
            .collect();
        habit(&opens, now)
    }

    /// The pending suggestion, if it is still answerable. Taking it clears it.
    pub(crate) fn take_offer(&self) -> Option<Offer> {
        let offer = self.offer.lock().expect("offer").take()?;
        (offer.at.elapsed().as_secs() <= OFFER_SECONDS).then_some(offer)
    }

    /// You said no to a suggestion.
    pub(crate) fn decline_offer(&self, kind: Kind) {
        self.proactive.lock().expect("proactive").declined(kind);
    }

    /// `proactive.on` / `proactive.off`.
    pub(crate) fn run_proactive_action(&self, action: &Action) -> ActionResult {
        let on = action.verb == "on";
        self.proactive.lock().expect("proactive").off_for_session = !on;
        if !on {
            self.offer.lock().expect("offer").take();
            return ActionResult::ok(
                "Okay, no more suggestions until Kayra restarts. Say turn on suggestions to bring them back.",
            );
        }
        if !self.suggestions.enabled {
            return ActionResult::ok(
                "Suggestions are switched off in config.toml. Set enabled = true under [suggestions] to use them.",
            );
        }
        ActionResult::ok("Suggestions are on. I'll keep them rare.")
    }
}

/// An app you opened on at least 3 different days of the last 14, within half an hour of the
/// time of day `now`, and not yet today. `opens` are (local time, app) from the audit log.
pub fn habit(opens: &[(NaiveDateTime, String)], now: NaiveDateTime) -> Option<String> {
    let window = Duration::minutes(30);
    let mut days: HashMap<String, std::collections::HashSet<chrono::NaiveDate>> = HashMap::new();
    for (at, app) in opens {
        let app = app.to_lowercase();
        if at.date() == now.date() {
            // Already opened today: not a suggestion today.
            days.insert(app.clone(), Default::default());
            days.get_mut(&app)
                .expect("just inserted")
                .insert(now.date());
            continue;
        }
        if now - *at > Duration::days(14) {
            continue;
        }
        let same_time = at.date().and_time(now.time());
        if (*at - same_time).abs() <= window {
            days.entry(app).or_default().insert(at.date());
        }
    }
    let mut best: Option<(String, usize)> = None;
    for (app, set) in days {
        if set.contains(&now.date()) {
            continue;
        }
        if set.len() >= 3 && best.as_ref().is_none_or(|(_, n)| set.len() > *n) {
            best = Some((app, set.len()));
        }
    }
    best.map(|(app, _)| app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 24)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    fn present() -> Signals {
        Signals {
            presence: Presence {
                idle_secs: Some(10),
                busy: Some(false),
            },
            since_you_spoke: Some(600),
            ..Signals::default()
        }
    }

    #[test]
    fn battery_once_per_discharge() {
        let s = SuggestionSettings {
            break_minutes: 0,
            ..SuggestionSettings::default()
        };
        let mut e = Engine::default();
        let mut sig = present();
        sig.battery = Some((12, false));
        let first = e.tick(&s, &sig, at(10, 0)).unwrap();
        assert_eq!(first.kind, Kind::Battery);
        assert!(e.tick(&s, &sig, at(14, 0)).is_none(), "once per discharge");
        sig.battery = Some((40, true));
        assert!(e.tick(&s, &sig, at(15, 0)).is_none());
        sig.battery = Some((12, false));
        assert!(
            e.tick(&s, &sig, at(16, 0)).is_some(),
            "re-armed by charging"
        );
    }

    #[test]
    fn never_at_a_bad_moment() {
        let s = SuggestionSettings::default();
        let mut sig = present();
        sig.battery = Some((10, false));
        for bad in [
            Signals {
                kayra_busy: true,
                ..sig.clone()
            },
            Signals {
                since_you_spoke: Some(30),
                ..sig.clone()
            },
            Signals {
                presence: Presence {
                    idle_secs: Some(10),
                    busy: Some(true),
                },
                ..sig.clone()
            },
            Signals {
                presence: Presence {
                    idle_secs: Some(900),
                    busy: Some(false),
                },
                ..sig.clone()
            },
        ] {
            assert!(
                Engine::default().tick(&s, &bad, at(10, 0)).is_none(),
                "{bad:?}"
            );
        }
        assert!(
            Engine::default().tick(&s, &sig, at(23, 0)).is_none(),
            "quiet hours"
        );
        assert!(
            Engine::default().tick(&s, &sig, at(7, 59)).is_none(),
            "quiet hours"
        );
        let mut off = Engine {
            off_for_session: true,
            ..Engine::default()
        };
        assert!(off.tick(&s, &sig, at(10, 0)).is_none());
    }

    #[test]
    fn budget_and_spacing() {
        let s = SuggestionSettings {
            max_per_day: 2,
            ..SuggestionSettings::default()
        };
        let mut e = Engine::default();
        let mut sig = present();
        sig.messages = Some("2 from WhatsApp".into());
        sig.message_count = 2;
        assert!(e.tick(&s, &sig, at(9, 0)).is_some());
        assert!(
            e.tick(&s, &sig, at(9, 10)).is_none(),
            "20 minutes between any two"
        );
        sig.messages = Some("1 from Outlook".into());
        sig.message_count = 1;
        assert!(
            e.tick(&s, &sig, at(9, 30)).is_none(),
            "messages wait 45 minutes"
        );
        assert!(e.tick(&s, &sig, at(9, 50)).is_some());
        sig.messages = Some("3 from Teams".into());
        assert!(e.tick(&s, &sig, at(11, 0)).is_none(), "two a day here");
    }

    #[test]
    fn a_no_doubles_the_wait() {
        let s = SuggestionSettings::default();
        let mut e = Engine::default();
        let mut sig = present();
        sig.messages = Some("1 from WhatsApp".into());
        sig.message_count = 1;
        assert!(e.tick(&s, &sig, at(9, 0)).is_some());
        e.declined(Kind::Messages);
        sig.messages = Some("2 from WhatsApp".into());
        assert!(e.tick(&s, &sig, at(9, 50)).is_none());
        assert!(e.tick(&s, &sig, at(10, 31)).is_some());
    }

    #[test]
    fn breaks_after_a_long_stretch() {
        let s = SuggestionSettings::default();
        let mut e = Engine::default();
        let sig = present();
        assert!(e.tick(&s, &sig, at(9, 0)).is_none());
        assert!(e.tick(&s, &sig, at(10, 0)).is_none());
        let away = Signals {
            presence: Presence {
                idle_secs: Some(400),
                busy: Some(false),
            },
            ..sig.clone()
        };
        e.tick(&s, &away, at(10, 10));
        assert!(
            e.tick(&s, &sig, at(11, 0)).is_none(),
            "the pause restarted the clock"
        );
        assert!(e.tick(&s, &sig, at(12, 20)).is_none());
        let b = e.tick(&s, &sig, at(12, 31)).unwrap();
        assert_eq!(b.kind, Kind::Break);
        assert_eq!(b.follow_up.as_deref(), Some("set a timer for 5 minutes"));
    }

    #[test]
    fn habits_from_the_log() {
        let day = |d: u32, h: u32, m: u32| {
            NaiveDate::from_ymd_opt(2026, 12, d)
                .unwrap()
                .and_hms_opt(h, m, 0)
                .unwrap()
        };
        let mut opens = vec![
            (day(20, 9, 5), "Outlook".to_owned()),
            (day(21, 8, 50), "outlook".to_owned()),
            (day(22, 9, 20), "Outlook".to_owned()),
            (day(22, 15, 0), "spotify".to_owned()),
        ];
        assert_eq!(habit(&opens, day(24, 9, 0)).as_deref(), Some("outlook"));
        assert_eq!(habit(&opens, day(24, 15, 0)), None, "only once at 3 PM");
        opens.push((day(24, 8, 30), "Outlook".to_owned()));
        assert_eq!(habit(&opens, day(24, 9, 0)), None, "already opened today");
    }
}
