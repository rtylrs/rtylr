use chrono::{DateTime, Datelike, Days, Months, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use chrono_tz::Tz;
use onion_finance_reports::domain::Range;
use onion_platform::dates::{day_bounds, local_instant};

/// Local days of a business, with the UTC instants they start and stop at.
/// Sales carry an instant, invoices and expenses carry a local date.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub first: NaiveDate,
    pub last: NaiveDate,
    pub from: NaiveDateTime,
    pub until: NaiveDateTime,
}
impl Span {
    pub fn days(first: NaiveDate, last: NaiveDate, tz: Tz) -> Self {
        let (from, until) = day_bounds(first, last, tz);
        Self {
            first,
            last,
            from,
            until,
        }
    }
    pub fn range(r: &Range, tz: Tz) -> Self {
        Self::days(r.start, r.end, tz)
    }
    /// This month so far, and the same stretch of last month, never past its end.
    pub fn month_to_date(now: DateTime<Utc>, tz: Tz) -> [Self; 2] {
        let local = now.with_timezone(&tz).naive_local();
        let first = local.date() - Days::new(local.day0().into());
        let prior = first - Months::new(1);
        let month_end = first - Days::new(1);
        let reached = prior.and_time(NaiveTime::MIN) + (local - first.and_time(NaiveTime::MIN));
        let current = Self::days(first, local.date(), tz);
        let previous = Self::days(prior, reached.date().min(month_end), tz);
        [
            Self {
                until: now.naive_utc(),
                ..current
            },
            Self {
                until: local_instant(reached, tz).min(current.from),
                ..previous
            },
        ]
    }
}
/// The local day of a quarter hour, counted from 1970 in UTC. Every time zone
/// is a whole number of quarter hours from UTC, so a slot never spans two days.
pub fn slot_day(slot: i64, tz: Tz) -> Option<NaiveDate> {
    DateTime::from_timestamp(slot * 900, 0).map(|t| t.with_timezone(&tz).date_naive())
}
