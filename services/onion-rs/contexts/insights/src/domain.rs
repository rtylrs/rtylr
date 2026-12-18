use chrono::{Days, NaiveDate};
use onion_finance_reports::domain::Range;
use onion_platform::dates::parse_date_strict;
pub fn period(raw: &str, today: NaiveDate, calendar: bool) -> Option<Range> {
    let raw = raw.trim();
    if calendar {
        let value = raw.to_ascii_lowercase();
        let key = value.strip_prefix("this_").unwrap_or(&value);
        if matches!(key, "month" | "quarter" | "year") {
            return Some(Range::new(key.into(), &today.to_string()));
        }
    }
    let (from, to) = raw.split_once(',').unwrap_or((raw, ""));
    let start = if from.trim().is_empty() {
        today - Days::new(30)
    } else {
        parse_date_strict(from.trim())?
    };
    let mut end = if to.trim().is_empty() {
        today
    } else {
        parse_date_strict(to.trim())?
    };
    // An implicit start retains the current time; an explicit end is midnight.
    if from.trim().is_empty() && !to.trim().is_empty() {
        end = end.pred_opt()?
    }
    (start <= end).then(|| Range {
        start,
        end,
        period: raw.into(),
    })
}
pub fn cents(v: f64) -> i64 {
    (v * 100. + 0.5) as i64
}
pub fn major(v: i64) -> f64 {
    v as f64 / 100.
}
