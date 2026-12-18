//! Date helpers shared by HR screens. Area-specific math lives next to its
//! screen with its tests.

use jiff::civil::{Date, Weekday};

/// `YYYY-MM-DD` (or the date part of an RFC 3339 timestamp).
pub fn parse_date(raw: &str) -> Option<Date> {
    let raw = raw.trim();
    let head = raw.get(..10).unwrap_or(raw);
    head.parse::<Date>().ok().filter(|d| d.year() > 1)
}

pub fn iso(d: Date) -> String {
    d.to_string()
}

/// Monday of the week containing `d`; HR weeks start on Monday.
pub fn week_start(d: Date) -> Date {
    let back = d.weekday().to_monday_zero_offset() as i64;
    d.checked_sub(jiff::Span::new().days(back)).unwrap_or(d)
}

pub fn add_days(d: Date, n: i64) -> Date {
    d.checked_add(jiff::Span::new().days(n)).unwrap_or(d)
}

pub fn first_of_month(d: Date) -> Date {
    d.first_of_month()
}

pub fn last_of_month(d: Date) -> Date {
    d.last_of_month()
}

/// Inclusive day count of `start..=end`; zero when reversed.
pub fn days_inclusive(start: Date, end: Date) -> i64 {
    if end < start {
        return 0;
    }
    (end - start).get_days() as i64 + 1
}

/// Working days in `start..=end`, skipping Saturday and Sunday.
pub fn weekdays_inclusive(start: Date, end: Date) -> i64 {
    let mut n = 0;
    let mut d = start;
    while d <= end {
        if !matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday) {
            n += 1;
        }
        d = add_days(d, 1);
    }
    n
}

/// `HH:MM` → minutes after midnight.
pub fn parse_hhmm(raw: &str) -> Option<i64> {
    let (h, m) = raw.trim().split_once(':')?;
    let (h, m): (i64, i64) = (h.parse().ok()?, m.get(..2).unwrap_or(m).parse().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// Minutes from `start` to `end`, wrapping past midnight for night shifts.
pub fn span_minutes(start: &str, end: &str) -> Option<i64> {
    let (s, e) = (parse_hhmm(start)?, parse_hhmm(end)?);
    Some(if e >= s { e - s } else { e + 24 * 60 - s })
}

/// `90` → `1h 30m`.
pub fn hours_label(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, m) => format!("{m}m"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        days_inclusive, hours_label, parse_date, parse_hhmm, span_minutes, week_start,
        weekdays_inclusive,
    };

    #[test]
    fn dates_and_weeks() {
        let d = parse_date("2026-12-10T08:00:00Z").unwrap();
        assert_eq!(week_start(d).to_string(), "2026-12-07");
        assert!(parse_date("0001-01-01").is_none());
        assert!(parse_date("nope").is_none());
        let (a, b) = (
            parse_date("2026-12-07").unwrap(),
            parse_date("2026-12-13").unwrap(),
        );
        assert_eq!(days_inclusive(a, b), 7);
        assert_eq!(weekdays_inclusive(a, b), 5);
        assert_eq!(days_inclusive(b, a), 0);
    }

    #[test]
    fn clock_times_and_overnight_spans() {
        assert_eq!(parse_hhmm("09:30"), Some(570));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(span_minutes("22:00", "06:00"), Some(480));
        assert_eq!(span_minutes("09:00", "17:30"), Some(510));
        assert_eq!(hours_label(90), "1h 30m");
        assert_eq!(hours_label(45), "45m");
    }
}
