//! Which routines fire, given what the PC looks like now.
//!
//! The engine is a pure state machine: the core reads the PC every few seconds (only the parts
//! the enabled routines need, see [`Needs`]), hands the [`Snapshot`] to [`Engine::tick`] and
//! runs whatever comes back. Every trigger fires on a change, so "when the battery drops below
//! 20%" fires once, not every five seconds while it stays low.

use crate::model::{Routine, Trigger};
use crate::schedule::next_due;
use chrono::{Duration, NaiveDateTime};
use std::collections::HashMap;

/// How long the Downloads folder must stay free of partial files before a download counts as
/// finished. Browsers rename the partial file at the very end; some pause between files.
pub const DOWNLOAD_QUIET: Duration = Duration::seconds(15);

/// What the PC looks like now. `None` means "not read" (or unreadable): a trigger never
/// fires or re-arms on an unknown.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Running process names, lowercase, without ".exe".
    pub processes: Option<Vec<String>>,
    /// True while the Downloads folder holds partial downloads.
    pub downloading: Option<bool>,
    /// (percent, charging).
    pub battery: Option<(u8, bool)>,
    /// The joined Wi-Fi network; `Some(None)` means not on Wi-Fi.
    pub wifi: Option<Option<String>>,
}

/// Which parts of the PC the enabled routines need read. Nothing is read that no routine
/// uses, so an idle Kayra costs nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Needs {
    pub processes: bool,
    pub downloads: bool,
    pub battery: bool,
    pub wifi: bool,
}

impl Needs {
    pub fn any(&self) -> bool {
        self.processes || self.downloads || self.battery || self.wifi
    }
}

#[derive(Debug, Clone, Default)]
struct State {
    /// Time: when it is next due.
    due: Option<NaiveDateTime>,
    /// App opened/closed: was it running at the last look.
    running: Option<bool>,
    /// Downloads: saw a partial file since the last fire; when the folder went quiet.
    armed: bool,
    quiet_since: Option<NaiveDateTime>,
    /// Wi-Fi: the network at the last look.
    ssid: Option<Option<String>>,
    /// Startup: already fired in this run of Kayra.
    done: bool,
}

/// Maps an app name from a trigger ("vs code") to process names ("code").
pub type AppResolver = Box<dyn Fn(&str) -> Vec<String> + Send + Sync>;

pub struct Engine {
    states: HashMap<String, State>,
    resolve_app: AppResolver,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new(Box::new(|app| vec![default_process_name(app)]))
    }
}

/// "Visual Studio Code.exe" -> "visualstudiocode": the fallback when the catalogue doesn't
/// know an app.
pub fn default_process_name(app: &str) -> String {
    app.to_lowercase()
        .trim_end_matches(".exe")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

impl Engine {
    pub fn new(resolve_app: AppResolver) -> Self {
        Self {
            states: HashMap::new(),
            resolve_app,
        }
    }

    /// What to read for these routines.
    pub fn needs(routines: &[Routine]) -> Needs {
        let mut needs = Needs::default();
        for r in routines.iter().filter(|r| r.enabled) {
            match r.trigger {
                Trigger::AppOpened { .. } | Trigger::AppClosed { .. } => needs.processes = true,
                Trigger::DownloadFinished {} => needs.downloads = true,
                Trigger::BatteryBelow { .. } => needs.battery = true,
                Trigger::WifiJoined { .. } => needs.wifi = true,
                _ => {}
            }
        }
        needs
    }

    fn app_running(&self, app: &str, processes: &[String]) -> bool {
        let candidates = (self.resolve_app)(app);
        processes.iter().any(|p| {
            candidates
                .iter()
                .any(|c| p == c || (c.len() >= 4 && p.contains(c.as_str())))
        })
    }

    /// The routines (by name) that fire now. Call it every few seconds.
    pub fn tick(
        &mut self,
        routines: &[Routine],
        now: NaiveDateTime,
        snap: &Snapshot,
    ) -> Vec<String> {
        let live: Vec<String> = routines.iter().map(Routine::trigger_key).collect();
        self.states.retain(|key, _| live.contains(key));

        let mut fired = Vec::new();
        for routine in routines.iter().filter(|r| r.enabled) {
            let key = routine.trigger_key();
            let mut state = self.states.remove(&key).unwrap_or_default();
            if self.check(routine, &mut state, now, snap) {
                fired.push(routine.name.clone());
            }
            self.states.insert(key, state);
        }
        fired
    }

    fn check(&self, routine: &Routine, s: &mut State, now: NaiveDateTime, snap: &Snapshot) -> bool {
        match &routine.trigger {
            Trigger::Time { at, days, date } => {
                // First sight: due at the next matching time from now, never in the past.
                let due = *s.due.get_or_insert_with(|| {
                    next_due(at, days, date.as_deref(), now - Duration::seconds(1))
                        .unwrap_or(NaiveDateTime::MAX)
                });
                if now >= due {
                    s.due = Some(
                        next_due(at, days, date.as_deref(), now).unwrap_or(NaiveDateTime::MAX),
                    );
                    return true;
                }
                false
            }
            Trigger::AppOpened { app } | Trigger::AppClosed { app } => {
                let Some(processes) = &snap.processes else {
                    return false;
                };
                let running = self.app_running(app, processes);
                let before = s.running.replace(running);
                let opened = matches!(routine.trigger, Trigger::AppOpened { .. });
                match before {
                    Some(was) => (opened && !was && running) || (!opened && was && !running),
                    None => false,
                }
            }
            Trigger::DownloadFinished {} => {
                let Some(busy) = snap.downloading else {
                    return false;
                };
                if busy {
                    s.armed = true;
                    s.quiet_since = None;
                    return false;
                }
                if !s.armed {
                    return false;
                }
                let since = *s.quiet_since.get_or_insert(now);
                if now - since >= DOWNLOAD_QUIET {
                    s.armed = false;
                    s.quiet_since = None;
                    return true;
                }
                false
            }
            Trigger::BatteryBelow { percent } => {
                let Some((level, charging)) = snap.battery else {
                    return false;
                };
                // "armed" here means "allowed to fire": true until it fires, true again once
                // the battery is charging or back above the level.
                if s.running.is_none() {
                    s.running = Some(true);
                }
                if charging || level >= percent.saturating_add(3) {
                    s.running = Some(true);
                    return false;
                }
                if level < *percent && s.running == Some(true) {
                    s.running = Some(false);
                    return true;
                }
                false
            }
            Trigger::WifiJoined { ssid } => {
                let Some(now_ssid) = snap.wifi.clone() else {
                    return false;
                };
                let matches = |n: &Option<String>| {
                    n.as_deref()
                        .is_some_and(|n| n.eq_ignore_ascii_case(ssid.trim()))
                };
                let before = s.ssid.replace(now_ssid.clone());
                match before {
                    Some(prev) => matches(&now_ssid) && !matches(&prev),
                    None => false,
                }
            }
            Trigger::Startup {} => {
                if s.done {
                    return false;
                }
                s.done = true;
                true
            }
            Trigger::Phrase { .. } => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Step;

    fn routine(name: &str, trigger: Trigger) -> Routine {
        Routine {
            name: name.into(),
            enabled: true,
            once: false,
            trigger,
            steps: vec![Step::Say { text: "hi".into() }],
            approved: vec![],
            created: String::new(),
        }
    }

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    #[test]
    fn time_fires_once_at_the_time() {
        let r = vec![routine(
            "tea",
            Trigger::Time {
                at: "16:00".into(),
                days: vec![],
                date: None,
            },
        )];
        let mut e = Engine::default();
        let none = Snapshot::default();
        assert!(e.tick(&r, at("2026-12-24 15:59:55"), &none).is_empty());
        assert_eq!(e.tick(&r, at("2026-12-24 16:00:02"), &none), vec!["tea"]);
        assert!(e.tick(&r, at("2026-12-24 16:00:07"), &none).is_empty());
        assert_eq!(e.tick(&r, at("2026-12-25 16:00:01"), &none), vec!["tea"]);
    }

    #[test]
    fn a_time_already_past_today_waits_for_tomorrow() {
        let r = vec![routine(
            "tea",
            Trigger::Time {
                at: "16:00".into(),
                days: vec![],
                date: None,
            },
        )];
        let mut e = Engine::default();
        assert!(
            e.tick(&r, at("2026-12-24 17:00:00"), &Snapshot::default())
                .is_empty()
        );
    }

    #[test]
    fn app_closed_needs_to_have_seen_it_running() {
        let r = vec![routine(
            "after ps",
            Trigger::AppClosed {
                app: "Photoshop".into(),
            },
        )];
        let mut e = Engine::default();
        let t = at("2026-12-24 10:00:00");
        let with = |p: &[&str]| Snapshot {
            processes: Some(p.iter().map(|s| (*s).to_owned()).collect()),
            ..Default::default()
        };
        assert!(
            e.tick(&r, t, &with(&["explorer"])).is_empty(),
            "not running at first look"
        );
        assert!(e.tick(&r, t, &with(&["explorer"])).is_empty());
        assert!(e.tick(&r, t, &with(&["explorer", "photoshop"])).is_empty());
        assert!(
            e.tick(&r, t, &Snapshot::default()).is_empty(),
            "unknown changes nothing"
        );
        assert_eq!(e.tick(&r, t, &with(&["explorer"])), vec!["after ps"]);
        assert!(e.tick(&r, t, &with(&["explorer"])).is_empty());
    }

    #[test]
    fn app_opened_uses_the_resolver() {
        let r = vec![routine(
            "code",
            Trigger::AppOpened {
                app: "vs code".into(),
            },
        )];
        let mut e = Engine::new(Box::new(|app| {
            if app == "vs code" {
                vec!["code".into()]
            } else {
                vec![]
            }
        }));
        let t = at("2026-12-24 10:00:00");
        let with = |p: &[&str]| Snapshot {
            processes: Some(p.iter().map(|s| (*s).to_owned()).collect()),
            ..Default::default()
        };
        assert!(e.tick(&r, t, &with(&[])).is_empty());
        assert_eq!(e.tick(&r, t, &with(&["code"])), vec!["code"]);
    }

    #[test]
    fn download_finished_after_a_quiet_spell() {
        let r = vec![routine("dl", Trigger::DownloadFinished {})];
        let mut e = Engine::default();
        let snap = |busy| Snapshot {
            downloading: Some(busy),
            ..Default::default()
        };
        assert!(
            e.tick(&r, at("2026-12-24 10:00:00"), &snap(false))
                .is_empty(),
            "nothing to wait for"
        );
        assert!(
            e.tick(&r, at("2026-12-24 10:00:05"), &snap(true))
                .is_empty()
        );
        assert!(
            e.tick(&r, at("2026-12-24 10:00:10"), &snap(false))
                .is_empty()
        );
        assert!(
            e.tick(&r, at("2026-12-24 10:00:15"), &snap(true))
                .is_empty(),
            "next file started"
        );
        assert!(
            e.tick(&r, at("2026-12-24 10:00:20"), &snap(false))
                .is_empty()
        );
        assert_eq!(
            e.tick(&r, at("2026-12-24 10:00:36"), &snap(false)),
            vec!["dl"]
        );
        assert!(
            e.tick(&r, at("2026-12-24 10:01:00"), &snap(false))
                .is_empty()
        );
    }

    #[test]
    fn battery_fires_once_and_rearms_on_charge() {
        let r = vec![routine("low", Trigger::BatteryBelow { percent: 20 })];
        let mut e = Engine::default();
        let t = at("2026-12-24 10:00:00");
        let b = |p, c| Snapshot {
            battery: Some((p, c)),
            ..Default::default()
        };
        assert!(e.tick(&r, t, &b(40, false)).is_empty());
        assert_eq!(e.tick(&r, t, &b(19, false)), vec!["low"]);
        assert!(e.tick(&r, t, &b(18, false)).is_empty());
        assert!(e.tick(&r, t, &b(18, true)).is_empty(), "plugged in re-arms");
        assert_eq!(e.tick(&r, t, &b(17, false)), vec!["low"]);
    }

    #[test]
    fn wifi_and_startup() {
        let r = vec![
            routine(
                "home",
                Trigger::WifiJoined {
                    ssid: "HomeNet".into(),
                },
            ),
            routine("boot", Trigger::Startup {}),
        ];
        let mut e = Engine::default();
        let t = at("2026-12-24 10:00:00");
        let w = |s: Option<&str>| Snapshot {
            wifi: Some(s.map(str::to_owned)),
            ..Default::default()
        };
        assert_eq!(e.tick(&r, t, &w(None)), vec!["boot"]);
        assert_eq!(e.tick(&r, t, &w(Some("homenet"))), vec!["home"]);
        assert!(e.tick(&r, t, &w(Some("HomeNet"))).is_empty());
    }

    #[test]
    fn needs_only_what_is_used() {
        let mut rs = vec![
            routine("a", Trigger::BatteryBelow { percent: 20 }),
            routine("b", Trigger::Startup {}),
        ];
        let n = Engine::needs(&rs);
        assert!(n.battery && !n.processes && !n.downloads && !n.wifi);
        rs[0].enabled = false;
        assert!(!Engine::needs(&rs).any());
    }
}
