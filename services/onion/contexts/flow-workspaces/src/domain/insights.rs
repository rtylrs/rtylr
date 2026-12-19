use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime};
use std::collections::HashMap;

pub const THROUGHPUT_WEEKS: usize = 6;
pub const VELOCITY_CYCLES: usize = 6;
pub const CYCLE_TIME_DAYS: i64 = 90;
const MAX_BURNDOWN_DAYS: i64 = 366;

#[derive(Debug, Default)]
pub struct Snapshot {
    pub cycle_time: f64,
    pub total_tasks: i64,
    pub done_tasks: i64,
    pub velocity: Vec<Velocity>,
    pub burndown: Vec<Burndown>,
    pub throughput: Vec<(String, i64)>,
    pub members: Vec<MemberMinutes>,
}

pub struct ResolvedMember {
    pub id: String,
    pub name: String,
    pub hours: f64,
}

#[derive(Debug)]
pub struct Velocity {
    pub cycle: String,
    pub completed: i64,
    pub total: i64,
    pub completion_rate: f64,
}

#[derive(Debug)]
pub struct Burndown {
    pub day: i32,
    pub ideal: f64,
    pub actual: f64,
}

#[derive(Debug)]
pub struct MemberMinutes {
    pub user_id: i64,
    pub minutes: i64,
}

#[derive(Debug)]
pub struct RoadmapProject {
    pub id: i64,
    pub workspace_id: i64,
    pub name: String,
    pub color: String,
    pub description: String,
    pub start_date: String,
    pub target_date: String,
    pub task_count: i64,
    pub done_count: i64,
}

#[derive(Debug)]
pub struct WorkloadMember {
    pub user_id: i64,
    pub task_count: i64,
}

#[derive(Debug)]
pub struct WorkloadTask {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub priority: String,
    pub due_date: String,
}

pub fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn week_start(day: NaiveDate) -> NaiveDate {
    let days = i64::from(day.weekday().num_days_from_monday());
    day.checked_sub_days(Days::new(days as u64)).unwrap_or(day)
}

pub fn weekly_throughput(
    by_day: &HashMap<String, i64>,
    today: NaiveDate,
    weeks: usize,
) -> Vec<(String, i64)> {
    let first = week_start(today)
        .checked_sub_days(Days::new((7 * (weeks as i64 - 1)) as u64))
        .unwrap_or(today);
    let mut out = (0..weeks)
        .map(|i| {
            let week = first
                .checked_add_days(Days::new((7 * i as i64) as u64))
                .unwrap_or(first);
            (week.to_string(), 0i64)
        })
        .collect::<Vec<_>>();
    for (day, count) in by_day {
        let Ok(at) = NaiveDate::parse_from_str(day, "%Y-%m-%d") else {
            continue;
        };
        if at < first {
            continue;
        }
        let index = (at - first).num_days() / 7;
        if index >= 0 && (index as usize) < weeks {
            out[index as usize].1 += count;
        }
    }
    out
}

pub fn cycle_burndown(
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    today: NaiveDate,
    completions: &[Option<NaiveDateTime>],
) -> Vec<Burndown> {
    let zero = NaiveDate::from_ymd_opt(1, 1, 1).unwrap_or(today);
    let start = start.unwrap_or(zero);
    let end = end.unwrap_or(zero);
    let total = completions.len() as i64;
    if total == 0 || end < start || today < start {
        return vec![];
    }
    let mut span = (end - start).num_days();
    if span > MAX_BURNDOWN_DAYS {
        span = MAX_BURNDOWN_DAYS;
    }
    let mut last = (today - start).num_days();
    if last > span {
        last = span;
    }
    if last == 0 && span > 0 {
        last = 1;
    }
    let mut points = Vec::with_capacity((last + 1) as usize);
    for d in 0..=last {
        let day_end = start
            .checked_add_days(Days::new((d + 1) as u64))
            .unwrap_or(start)
            .and_time(NaiveTime::MIN);
        let mut remaining = total;
        for at in completions {
            if at.is_some_and(|at| at < day_end) {
                remaining -= 1;
            }
        }
        let ideal = if span > 0 {
            round1(total as f64 * (1.0 - d as f64 / span as f64))
        } else {
            0.0
        };
        points.push(Burndown {
            day: d as i32,
            ideal,
            actual: remaining as f64,
        });
    }
    points
}

pub fn cycle_zero(date: Option<NaiveDate>) -> NaiveDate {
    date.unwrap_or_else(|| NaiveDate::from_ymd_opt(1, 1, 1).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

    #[test]
    fn insights_series_follow_go_rules() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 25).unwrap();
        assert_eq!(week_start(today).to_string(), "2026-11-23".to_string());
        let mut by_day = HashMap::new();
        by_day.insert("2026-11-09".to_string(), 4);
        by_day.insert("2026-11-23".to_string(), 3);
        by_day.insert("2026-11-02".to_string(), 9);
        let weeks = weekly_throughput(&by_day, today, 6);
        assert_eq!(weeks.len(), 6);
        assert_eq!(weeks[0], ("2026-10-19".into(), 0));
        assert_eq!(weeks[3], ("2026-11-09".into(), 4));
        assert_eq!(weeks[5], ("2026-11-23".into(), 3));

        let start = Some(NaiveDate::from_ymd_opt(2026, 11, 23).unwrap());
        let end = Some(NaiveDate::from_ymd_opt(2026, 11, 24).unwrap());
        let completions = vec![
            Some(NaiveDateTime::new(
                NaiveDate::from_ymd_opt(2026, 11, 23).unwrap(),
                NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
            )),
            None,
            None,
        ];
        let points = cycle_burndown(start, end, start.unwrap(), &completions);
        assert_eq!(points.len(), 2);
        assert_eq!((points[0].day, points[0].actual), (0, 2.0));
        assert_eq!((points[1].day, points[1].actual), (1, 2.0));
        assert_eq!(points[0].ideal, 3.0);
        assert_eq!(points[1].ideal, 0.0);
        assert!(cycle_burndown(start, end, start.unwrap(), &[]).is_empty());
    }
}
