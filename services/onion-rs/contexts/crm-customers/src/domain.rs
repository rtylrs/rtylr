use crate::customer::ListCustomersRequest;
use chrono::{DateTime, Datelike, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
pub fn page(f: &mut ListCustomersRequest) -> i64 {
    if !(1..=100).contains(&f.page_size) {
        f.page_size = 20
    }
    f.page = f.page.clamp(1, i64::from(i32::MAX) / f.page_size + 1);
    (f.page - 1) * f.page_size
}
pub fn month(now: DateTime<Utc>, zone: &str) -> (NaiveDateTime, NaiveDateTime) {
    let tz = zone.trim().parse::<Tz>().unwrap_or(chrono_tz::UTC);
    let local = now.with_timezone(&tz);
    let start = |year, month| {
        let midnight = chrono::NaiveDate::from_ymd_opt(year, month, 1)
            .unwrap()
            .and_time(chrono::NaiveTime::MIN);
        for minutes in 0..=1440 {
            if let Some(v) = tz
                .from_local_datetime(&(midnight + chrono::Duration::minutes(minutes)))
                .earliest()
            {
                return v.naive_utc();
            }
        }
        midnight
    };
    (
        start(local.year(), local.month()),
        start(
            local.year() + i32::from(local.month() == 12),
            local.month() % 12 + 1,
        ),
    )
}
