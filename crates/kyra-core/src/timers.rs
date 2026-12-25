//! Countdown timers. Each runs as a tokio task and announces itself on the event bus.

use crate::events::Event;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast::Sender;
use tokio::task::JoinHandle;

struct Running {
    id: u64,
    label: String,
    ends: Instant,
    task: JoinHandle<()>,
}

#[derive(Clone, Default)]
pub struct Timers {
    inner: Arc<Mutex<(u64, Vec<Running>)>>,
}

/// "1 minute 30 seconds", "2 hours", "45 seconds".
pub fn spoken_duration(total: u64) -> String {
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    let part = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit}")
        } else {
            format!("{n} {unit}s")
        }
    };
    let mut parts = Vec::new();
    if h > 0 {
        parts.push(part(h, "hour"));
    }
    if m > 0 {
        parts.push(part(m, "minute"));
    }
    if s > 0 || parts.is_empty() {
        parts.push(part(s, "second"));
    }
    parts.join(" ")
}

impl Timers {
    pub fn start(&self, seconds: u64, bus: Sender<Event>) -> String {
        let label = format!("{} timer", spoken_duration(seconds));
        let mut guard = self.inner.lock().expect("timers");
        guard.0 += 1;
        let id = guard.0;
        let inner = self.inner.clone();
        let done_label = label.clone();
        let task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(seconds)).await;
            let _ = bus.send(Event::TimerFinished(done_label));
            inner.lock().expect("timers").1.retain(|t| t.id != id);
        });
        guard.1.push(Running {
            id,
            label: label.clone(),
            ends: Instant::now() + Duration::from_secs(seconds),
            task,
        });
        format!("Timer set for {}.", spoken_duration(seconds))
    }

    /// Cancels the timer that would ring soonest.
    pub fn cancel(&self) -> String {
        let mut guard = self.inner.lock().expect("timers");
        let list = &mut guard.1;
        if list.is_empty() {
            return "There's no timer running.".into();
        }
        let soonest = (0..list.len()).min_by_key(|&i| list[i].ends).unwrap_or(0);
        let t = list.remove(soonest);
        t.task.abort();
        format!("Cancelled the {}.", t.label)
    }

    pub fn status(&self) -> String {
        let guard = self.inner.lock().expect("timers");
        let now = Instant::now();
        match guard.1.iter().min_by_key(|t| t.ends) {
            None => "There's no timer running.".into(),
            Some(t) => {
                let left = t.ends.saturating_duration_since(now).as_secs();
                let more = guard.1.len() - 1;
                let extra = if more > 0 {
                    format!(" You have {more} more running.")
                } else {
                    String::new()
                };
                format!("{} left on the {}.{extra}", spoken_duration(left), t.label)
            }
        }
    }

    pub fn count(&self) -> usize {
        self.inner.lock().expect("timers").1.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        assert_eq!(spoken_duration(60), "1 minute");
        assert_eq!(spoken_duration(90), "1 minute 30 seconds");
        assert_eq!(spoken_duration(7200), "2 hours");
        assert_eq!(spoken_duration(0), "0 seconds");
    }

    #[tokio::test(start_paused = true)]
    async fn timer_rings_on_the_bus() {
        let (tx, mut rx) = tokio::sync::broadcast::channel(8);
        let timers = Timers::default();
        assert_eq!(timers.start(60, tx), "Timer set for 1 minute.");
        tokio::time::advance(Duration::from_secs(61)).await;
        assert_eq!(
            rx.recv().await.unwrap(),
            Event::TimerFinished("1 minute timer".into())
        );
    }

    #[tokio::test]
    async fn cancel_removes_soonest() {
        let (tx, _rx) = tokio::sync::broadcast::channel(8);
        let timers = Timers::default();
        timers.start(600, tx.clone());
        timers.start(60, tx);
        assert_eq!(timers.cancel(), "Cancelled the 1 minute timer.");
        assert_eq!(timers.count(), 1);
    }
}
