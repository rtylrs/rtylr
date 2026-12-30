use crate::domain::register::Window;

/// The UTC instants a Register report from one day to another starts and stops at.
fn bounds(zone: &str, from: &str, to: &str) -> Option<(String, String)> {
    let now = "2026-04-02T21:30:00Z".parse().unwrap();
    let window = Window::new(now, zone, "USD".into(), None, from, to)?;
    let text = |t: chrono::NaiveDateTime| t.format("%Y-%m-%d %H:%M").to_string();
    Some((text(window.start), text(window.end)))
}

#[test]
fn a_report_opens_on_the_days_the_clocks_change() {
    let beirut = |from, to| bounds("Asia/Beirut", from, to);
    let span = |from: &str, until: &str| Some((from.to_string(), until.to_string()));
    // Beirut has no 00:00 on 29 March 2026: the day starts at 01:00 and has 23 hours.
    assert_eq!(
        beirut("2026-03-29", "2026-03-29"),
        span("2026-03-28 22:00", "2026-03-29 21:00")
    );
    // The day before ends where it starts.
    assert_eq!(
        beirut("2026-03-28", "2026-03-28"),
        span("2026-03-27 22:00", "2026-03-28 22:00")
    );
    assert_eq!(
        beirut("2026-03-29", "2026-04-02"),
        span("2026-03-28 22:00", "2026-04-02 21:00")
    );
}

#[test]
fn a_report_covers_whole_local_days() {
    let span = |from: &str, until: &str| Some((from.to_string(), until.to_string()));
    // The clocks go back at midnight, so 24 October has 25 hours and 25 October 24.
    assert_eq!(
        bounds("Asia/Beirut", "2026-10-24", "2026-10-24"),
        span("2026-10-23 21:00", "2026-10-24 22:00")
    );
    assert_eq!(
        bounds("Asia/Beirut", "2026-10-25", "2026-10-25"),
        span("2026-10-24 22:00", "2026-10-25 22:00")
    );
    assert_eq!(
        bounds("Asia/Kathmandu", "2026-03-29", "2026-03-29"),
        span("2026-03-28 18:15", "2026-03-29 18:15")
    );
    let utc = span("2026-03-29 00:00", "2026-03-30 00:00");
    for zone in ["UTC", "", "Beirut time"] {
        assert_eq!(bounds(zone, "2026-03-29", "2026-03-29"), utc, "{zone:?}");
    }
    // Without dates: the last 31 days, up to today where the business is.
    assert_eq!(
        bounds("Asia/Beirut", "", ""),
        span("2026-03-03 22:00", "2026-04-03 21:00")
    );
    assert_eq!(bounds("Asia/Beirut", "2026-03-30", "2026-03-29"), None);
    assert_eq!(bounds("Asia/Beirut", "2026-02-30", "2026-03-29"), None);
}
