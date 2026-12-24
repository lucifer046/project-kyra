//! When a time trigger is next due.

use crate::model::{DAYS, parse_hhmm};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};

/// The first moment strictly after `after` when the trigger is due, or `None` if it never
/// will be again (a past `date`).
pub fn next_due(
    at: &str,
    days: &[String],
    date: Option<&str>,
    after: NaiveDateTime,
) -> Option<NaiveDateTime> {
    let (h, m) = parse_hhmm(at)?;
    if let Some(d) = date {
        let day = NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
        let due = day.and_hms_opt(h, m, 0)?;
        return (due > after).then_some(due);
    }
    for offset in 0..=7 {
        let day = after.date() + Duration::days(offset);
        let key = DAYS[day.weekday().num_days_from_monday() as usize];
        if !days.is_empty() && !days.iter().any(|d| d == key) {
            continue;
        }
        let due = day.and_hms_opt(h, m, 0)?;
        if due > after {
            return Some(due);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn daily_and_weekdays() {
        // 2026-12-24 is a Thursday.
        assert_eq!(
            next_due("07:30", &[], None, dt("2026-12-24 07:00")),
            Some(dt("2026-12-24 07:30"))
        );
        assert_eq!(
            next_due("07:30", &[], None, dt("2026-12-24 07:30")),
            Some(dt("2026-12-25 07:30"))
        );
        let weekdays: Vec<String> = ["mon", "tue", "wed", "thu", "fri"]
            .iter()
            .map(|d| (*d).to_owned())
            .collect();
        // Friday evening -> Monday morning.
        assert_eq!(
            next_due("09:00", &weekdays, None, dt("2026-12-25 18:00")),
            Some(dt("2026-12-28 09:00"))
        );
    }

    #[test]
    fn one_date() {
        assert_eq!(
            next_due("22:00", &[], Some("2026-12-24"), dt("2026-12-24 10:00")),
            Some(dt("2026-12-24 22:00"))
        );
        assert_eq!(
            next_due("22:00", &[], Some("2026-12-24"), dt("2026-12-24 23:00")),
            None
        );
    }
}
