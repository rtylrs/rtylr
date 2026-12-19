use chrono::{DateTime, Days, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;

pub type TicketTimes = (NaiveDateTime, Option<NaiveDateTime>);

pub struct Period {
    pub zone: Tz,
    pub start: NaiveDate,
    pub days: i32,
}

pub struct Stats {
    pub period: Period,
    pub hourly: [i32; 24],
    pub daily: Vec<i32>,
    pub ready: i32,
    pub average: i32,
    pub median: i32,
    pub longest: i32,
}

impl Period {
    pub fn new(zone: &str, requested: i32, now: DateTime<Utc>) -> Self {
        let zone = zone.parse().unwrap_or(chrono_tz::UTC);
        let days = if requested <= 0 {
            30
        } else {
            requested.min(90)
        };
        let start = now.with_timezone(&zone).date_naive() - Days::new((days - 1) as u64);
        Self { zone, start, days }
    }

    pub fn since(&self) -> Option<NaiveDateTime> {
        // Midnight can be skipped when daylight saving begins.
        let midnight = self.start.and_time(chrono::NaiveTime::MIN);
        (0..=1440).find_map(|minute| {
            self.zone
                .from_local_datetime(&(midnight + chrono::Duration::minutes(minute)))
                .earliest()
                .map(|t| t.naive_utc())
        })
    }

    pub fn count(self, tickets: Vec<TicketTimes>) -> Stats {
        let mut daily = vec![0; self.days as usize];
        let mut hourly = [0; 24];
        let mut waits = Vec::new();
        for (created, ready) in tickets {
            let local = created.and_utc().with_timezone(&self.zone);
            let index = (local.date_naive() - self.start).num_days();
            let Some(day) = daily.get_mut(index as usize) else {
                continue;
            };
            *day += 1;
            hourly[local.hour() as usize] += 1;
            if let Some(end) = ready.filter(|t| *t >= created) {
                waits.push((end - created).num_nanoseconds().unwrap_or(i64::MAX) as i128);
            }
        }
        waits.sort_unstable();
        let n = waits.len();
        let seconds = |ns: i128| ((ns + 500_000_000) / 1_000_000_000) as i32;
        let (average, median, longest) = if n == 0 {
            (0, 0, 0)
        } else {
            (
                seconds(waits.iter().sum::<i128>() / n as i128),
                seconds((waits[(n - 1) / 2] + waits[n / 2]) / 2),
                seconds(waits[n - 1]),
            )
        };
        Stats {
            period: self,
            hourly,
            daily,
            ready: n as i32,
            average,
            median,
            longest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_hour_counts_both_orders_and_measures_elapsed_time() {
        let now = Utc.with_ymd_and_hms(2026, 11, 1, 12, 0, 0).unwrap();
        let period = Period::new("America/New_York", 1, now);
        let start = period.since().unwrap();
        assert_eq!(start.hour(), 4);
        let first = start + chrono::Duration::hours(1);
        let second = first + chrono::Duration::hours(1);
        let stats = period.count(vec![
            (first, Some(second)),
            (second, Some(second + chrono::Duration::seconds(1))),
            (start, None),
            (start, Some(first - chrono::Duration::hours(2))),
            (start - chrono::Duration::seconds(1), None),
        ]);
        assert_eq!(stats.hourly[1], 2);
        assert_eq!(stats.daily, [4]);
        assert_eq!(
            (stats.ready, stats.average, stats.median, stats.longest),
            (2, 1801, 1801, 3600)
        );
    }
}
