use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;
use voxie_contracts::contracts::hub::notification::v1::types::DeliverySettings;

fn at(zone: Tz, day: NaiveDate, clock: &str) -> DateTime<Utc> {
    let local = day.and_time(NaiveTime::parse_from_str(clock, "%H:%M").unwrap_or_default());
    // The legacy time.Date probes the offset twice when a transition straddles the local time.
    let first = zone.offset_from_utc_datetime(&local).fix();
    let offset = zone.offset_from_utc_datetime(&(local - first)).fix();
    (local - offset).and_utc()
}

pub fn hold_until(settings: &DeliverySettings, now: DateTime<Utc>) -> DateTime<Utc> {
    let time = settings
        .paused_until
        .as_deref()
        .and_then(|v| v.parse::<DateTime<Utc>>().ok())
        .unwrap_or(now)
        .max(now);
    if !settings.quiet_enabled || settings.quiet_start == settings.quiet_end {
        return time;
    }
    let zone = settings.timezone.parse().unwrap_or(Tz::UTC);
    let today = time.with_timezone(&zone).date_naive();
    for day in [today.pred_opt().unwrap_or(today), today] {
        if settings.quiet_days & (1 << day.weekday().num_days_from_sunday()) == 0 {
            continue;
        }
        let start = at(zone, day, &settings.quiet_start);
        let mut end = at(zone, day, &settings.quiet_end);
        if end <= start {
            end = at(zone, day.succ_opt().unwrap_or(day), &settings.quiet_end)
        }
        if time >= start && time < end {
            return end;
        }
    }
    time
}

pub fn digest_due(
    settings: &DeliverySettings,
    now: DateTime<Utc>,
    last: Option<DateTime<Utc>>,
) -> Option<DateTime<Utc>> {
    let zone = settings.timezone.parse().unwrap_or(Tz::UTC);
    let slot = at(
        zone,
        now.with_timezone(&zone).date_naive(),
        &settings.digest_time,
    );
    (now >= slot && last.is_none_or(|previous| previous < slot)).then_some(slot)
}

#[cfg(test)]
mod tests {
    use super::super::preferences::defaults;
    use super::*;
    fn utc(value: &str) -> DateTime<Utc> {
        value.parse().unwrap()
    }
    #[test]
    fn pause_ends_in_friday_window_that_spills_into_saturday() {
        let settings = DeliverySettings {
            quiet_enabled: true,
            quiet_days: 1 << 5,
            timezone: "Asia/Beirut".into(),
            paused_until: Some("2026-12-18T23:00:00Z".into()),
            ..defaults()
        };
        let end = utc("2026-12-19T06:00:00Z");
        assert_eq!(hold_until(&settings, utc("2026-12-18T12:00:00Z")), end);
        assert_eq!(hold_until(&settings, end), end);
        let sunday = utc("2026-12-20T02:00:00Z");
        assert_eq!(hold_until(&settings, sunday), sunday);
    }
    #[test]
    fn repeated_hour_does_not_trigger_another_digest() {
        let settings = DeliverySettings {
            timezone: "America/New_York".into(),
            digest_time: "01:30".into(),
            ..defaults()
        };
        let slot = utc("2026-11-01T05:30:00Z");
        assert_eq!(digest_due(&settings, slot, None), Some(slot));
        assert_eq!(
            digest_due(&settings, utc("2026-11-01T06:30:00Z"), Some(slot)),
            None
        );
    }
}
