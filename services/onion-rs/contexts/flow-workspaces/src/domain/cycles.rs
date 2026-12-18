use chrono::{Days, NaiveDate, Utc};
use onion_platform::dates::parse_date_strict;
pub fn dates(start: &str, end: &str) -> Result<(NaiveDate, NaiveDate), &'static str> {
    let start = match start {
        "" => Utc::now().date_naive(),
        _ => parse_date_strict(start).ok_or("Invalid start_date")?,
    };
    let end = match end {
        "" => start.checked_add_days(Days::new(14)),
        _ => parse_date_strict(end),
    }
    .ok_or("Invalid end_date")?;
    if end < start {
        return Err("end_date cannot be before start_date");
    }
    Ok((start, end))
}
