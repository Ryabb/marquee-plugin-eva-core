//! Times as a page says them.

use crate::words::{Words, fill};

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// How long ago `at` was; both in seconds since 1970.
pub fn ago(w: &Words, now: i64, at: i64) -> String {
    match (now - at).max(0) {
        s if s < 2 * MINUTE => w.just_now.into(),
        s if s < 2 * HOUR => fill(w.minutes_ago, s / MINUTE),
        s if s < 2 * DAY => fill(w.hours_ago, s / HOUR),
        s => fill(w.days_ago, s / DAY),
    }
}

/// Whole days from `now` until `at`, at least one.
pub fn days_until(now: i64, at: i64) -> i64 {
    ((at - now + DAY - 1) / DAY).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::words;

    #[test]
    fn times_are_said_in_the_unit_that_fits() {
        let w = words("en");
        let said = |s| ago(w, 1_000_000, 1_000_000 - s);
        assert_eq!([said(-5), said(119), said(600), said(7200), said(3 * DAY)], ["just now", "just now", "10 minutes ago", "2 hours ago", "3 days ago"]);
        assert_eq!((days_until(0, 1), days_until(0, DAY), days_until(0, DAY + 1), days_until(5, 0)), (1, 1, 2, 1));
    }
}
