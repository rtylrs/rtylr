//! Attendance, time logging, timesheets, approvals and the operations board.

mod attendance;
mod logging;
mod operations;
mod timesheets;

use crate::config::{gated, gated_feature};
use crate::logic;
use rtylr_api::contracts::hr::time_entry::v1::TimeEntryPayload;
use rtylr_ui::prelude::*;

pub fn attendance(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| attendance::Attendance::new(window, cx)).into()
    })
}

pub fn time_logging(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated_feature(
        m,
        window,
        cx,
        |c| c.time_logging_enabled(),
        |_, window, cx| cx.new(|cx| logging::TimeLogging::new(window, cx)).into(),
    )
}

pub fn timesheets(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| timesheets::Timesheets::new(window, cx)).into()
    })
}

pub fn timesheet_detail(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |m, window, cx| {
        let id = m.id("id").unwrap_or(0);
        cx.new(|cx| timesheets::TimesheetDetail::new(id, window, cx))
            .into()
    })
}

pub fn timesheet_approvals(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| timesheets::Approvals::new(window, cx)).into()
    })
}

pub fn operations(m: &RouteMatch, window: &mut Window, cx: &mut App) -> AnyView {
    gated(m, window, cx, |_, window, cx| {
        cx.new(|cx| operations::Operations::new(window, cx)).into()
    })
}

// ---- Shared pure logic ----------------------------------------------------------

/// `0` → `0m`, like the web's `formatDuration`.
pub fn duration(minutes: i64) -> String {
    if minutes <= 0 {
        return "0m".into();
    }
    logic::hours_label(minutes)
}

/// Time of day for a unix-seconds timestamp; `—` when unset.
pub fn unix_time(secs: i64) -> String {
    if secs <= 0 {
        return "—".into();
    }
    jiff::Timestamp::from_second(secs)
        .map(|ts| format::time(&ts.to_string()))
        .unwrap_or_else(|_| "—".into())
}

/// `HH:MM:SS` for a running timer.
pub fn elapsed_label(seconds: i64) -> String {
    let s = seconds.max(0);
    format!("{:02}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

/// A stopped timer logs at least one minute, rounded to the nearest.
pub fn timer_minutes(seconds: i64) -> i64 {
    ((seconds as f64 / 60.0).round() as i64).max(1)
}

/// Entries grouped by date, newest first, each with its minute total.
pub fn group_by_date(entries: &[TimeEntryPayload]) -> Vec<(String, Vec<TimeEntryPayload>, i64)> {
    let mut groups: Vec<(String, Vec<TimeEntryPayload>, i64)> = Vec::new();
    for e in entries {
        let mins = e.duration_minutes as i64;
        match groups.iter_mut().find(|g| g.0 == e.date) {
            Some(g) => {
                g.1.push(e.clone());
                g.2 += mins;
            }
            None => groups.push((e.date.clone(), vec![e.clone()], mins)),
        }
    }
    groups.sort_by(|a, b| b.0.cmp(&a.0));
    groups
}

pub fn total_minutes(entries: &[TimeEntryPayload]) -> i64 {
    entries.iter().map(|e| e.duration_minutes as i64).sum()
}

/// Minutes per weekday, Monday first. Undated entries are skipped.
pub fn day_totals(entries: &[TimeEntryPayload]) -> [i64; 7] {
    let mut out = [0; 7];
    for e in entries {
        if let Some(d) = logic::parse_date(&e.date) {
            out[d.weekday().to_monday_zero_offset() as usize] += e.duration_minutes as i64;
        }
    }
    out
}

pub const WEEKDAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// `Dec 7 – Dec 13, 2026` style period label.
pub fn period_label(start: &str, end: &str) -> String {
    format!("{} – {}", format::date(start), format::date(end))
}

#[cfg(test)]
mod tests {
    use super::{day_totals, duration, elapsed_label, group_by_date, timer_minutes, total_minutes};
    use rtylr_api::contracts::hr::time_entry::v1::TimeEntryPayload;

    fn entry(date: &str, mins: i32) -> TimeEntryPayload {
        TimeEntryPayload {
            date: date.into(),
            duration_minutes: mins,
            ..Default::default()
        }
    }

    #[test]
    fn groups_entries_by_day_newest_first() {
        let rows = vec![
            entry("2026-12-07", 30),
            entry("2026-12-08", 60),
            entry("2026-12-07", 45),
        ];
        let groups = group_by_date(&rows);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].0, "2026-12-08");
        assert_eq!(groups[1].2, 75);
        assert_eq!(total_minutes(&rows), 135);
    }

    #[test]
    fn weekday_totals_are_monday_first() {
        // 2026-12-07 is a Monday, 2026-12-13 a Sunday.
        let totals = day_totals(&[
            entry("2026-12-07", 60),
            entry("2026-12-13", 15),
            entry("", 99),
        ]);
        assert_eq!(totals[0], 60);
        assert_eq!(totals[6], 15);
        assert_eq!(totals.iter().sum::<i64>(), 75);
    }

    #[test]
    fn timer_and_duration_labels() {
        assert_eq!(elapsed_label(3725), "01:02:05");
        assert_eq!(timer_minutes(10), 1);
        assert_eq!(timer_minutes(150), 3);
        assert_eq!(duration(0), "0m");
        assert_eq!(duration(125), "2h 5m");
    }
}
