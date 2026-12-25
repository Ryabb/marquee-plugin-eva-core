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

/// Seconds since 1970 of an ISO 8601 time in UTC (`2026-01-02T03:04:05Z`), its fraction left out.
pub fn seconds(iso: &str) -> Option<i64> {
    let (date, time) = iso.split_once('T')?;
    let numbers = |s: &str, by| s.split(by).map(|n| n.parse::<i64>().ok()).collect::<Option<Vec<_>>>();
    let (date, time) = (numbers(date, '-')?, numbers(time.trim_end_matches('Z').split('.').next()?, ':')?);
    let ([y, m, d], [hour, minute, second]) = (date[..].try_into().ok()?, time[..].try_into().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days by the civil calendar, its years taken to start in March so a leap day comes last.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some(days * DAY + hour * HOUR + minute * MINUTE + second)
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

    #[test]
    fn an_iso_time_reads_as_seconds_since_1970() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T12:30:05Z"), Some(1_709_209_805));
        assert_eq!(seconds("2026-01-01T00:00:00.123Z"), Some(1_767_225_600));
        for bad in ["", "2026-01-01", "2026-13-01T00:00:00Z", "2026-01-01T00:00", "soon"] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }
}
