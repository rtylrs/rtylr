use chrono::{Days, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use chrono_tz::Tz;

/// The UTC instant of a local time.
pub fn local_instant(local: NaiveDateTime, tz: Tz) -> NaiveDateTime {
    // A clock change can skip a local time, and once skipped a whole day: take
    // the first one that exists after it.
    (0..=24 * 4)
        .find_map(|quarter| {
            (local + Duration::minutes(15 * quarter))
                .and_local_timezone(tz)
                .earliest()
        })
        .map_or(local, |t| t.naive_utc())
}

/// The UTC instants the local days from `first` to `last` start and stop at. The
/// stop is the next local midnight, because a day can have 23 or 25 hours.
pub fn day_bounds(first: NaiveDate, last: NaiveDate, tz: Tz) -> (NaiveDateTime, NaiveDateTime) {
    let midnight = |day: NaiveDate| local_instant(day.and_time(NaiveTime::MIN), tz);
    (midnight(first), midnight(last + Days::new(1)))
}

pub fn date_pattern(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4]
            .iter()
            .chain(&bytes[5..7])
            .chain(&bytes[8..])
            .all(u8::is_ascii_digit)
}
pub fn parse_date_strict(value: &str) -> Option<NaiveDate> {
    if !date_pattern(value) {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(tz: Tz, first: &str, last: &str) -> (String, String) {
        let day = |text| parse_date_strict(text).unwrap();
        let (from, until) = day_bounds(day(first), day(last), tz);
        let text = |t: NaiveDateTime| t.format("%Y-%m-%d %H:%M").to_string();
        (text(from), text(until))
    }

    #[test]
    fn a_day_runs_from_one_local_midnight_to_the_next() {
        for (tz, first, last, from, until) in [
            // Beirut skips from 00:00 to 01:00 on 29 March 2026: 23 hours.
            (
                Tz::Asia__Beirut,
                "2026-03-29",
                "2026-03-29",
                "2026-03-28 22:00",
                "2026-03-29 21:00",
            ),
            (
                Tz::Asia__Beirut,
                "2026-03-28",
                "2026-03-28",
                "2026-03-27 22:00",
                "2026-03-28 22:00",
            ),
            // It goes back from 00:00 to 23:00 at the end of 24 October: 25 hours.
            (
                Tz::Asia__Beirut,
                "2026-10-24",
                "2026-10-24",
                "2026-10-23 21:00",
                "2026-10-24 22:00",
            ),
            (
                Tz::Asia__Beirut,
                "2026-10-25",
                "2026-10-25",
                "2026-10-24 22:00",
                "2026-10-25 22:00",
            ),
            // A run of days over the change.
            (
                Tz::Asia__Beirut,
                "2026-03-01",
                "2026-03-31",
                "2026-02-28 22:00",
                "2026-03-31 21:00",
            ),
            (
                Tz::Asia__Kathmandu,
                "2026-03-10",
                "2026-03-10",
                "2026-03-09 18:15",
                "2026-03-10 18:15",
            ),
            (
                Tz::UTC,
                "2026-03-29",
                "2026-03-29",
                "2026-03-29 00:00",
                "2026-03-30 00:00",
            ),
            // Samoa moved over the date line and had no 30 December 2011 at all.
            (
                Tz::Pacific__Apia,
                "2011-12-30",
                "2011-12-30",
                "2011-12-30 10:00",
                "2011-12-30 10:00",
            ),
        ] {
            assert_eq!(
                bounds(tz, first, last),
                (from.to_string(), until.to_string()),
                "{tz} {first}"
            );
        }
    }

    #[test]
    fn a_skipped_time_counts_as_the_first_one_after_it() {
        let instant = |text: &str| local_instant(text.parse().unwrap(), Tz::Asia__Beirut);
        let one = "2026-03-28T22:00:00".parse().unwrap();
        assert_eq!(instant("2026-03-29T00:30:00"), one);
        assert_eq!(instant("2026-03-29T01:00:00"), one);
        // 23:30 happens twice on 24 October: the first one counts.
        assert_eq!(
            instant("2026-10-24T23:30:00"),
            "2026-10-24T20:30:00".parse().unwrap()
        );
    }
}
