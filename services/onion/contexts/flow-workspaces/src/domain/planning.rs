use crate::time::{PlannedWorkloadDay, PlannedWorkloadTask};
use chrono::{Datelike, NaiveDate};
use std::collections::BTreeMap;
pub fn weekdays(raw: &str) -> Option<[bool; 7]> {
    if raw.trim().is_empty() {
        return Some([true, true, true, true, true, false, false]);
    }
    let mut days = [false; 7];
    for part in raw.split(',') {
        let n = part.trim().parse::<usize>().ok()?;
        *days.get_mut(n.checked_sub(1)?)? = true;
    }
    Some(days)
}
fn count(start: NaiveDate, len: i64, days: &[bool; 7]) -> i64 {
    let offset = start.weekday().num_days_from_monday() as usize;
    len / 7 * days.iter().filter(|d| **d).count() as i64
        + (0..(len % 7) as usize)
            .filter(|i| days[(offset + i) % 7])
            .count() as i64
}
pub fn distribute(
    tasks: &mut Vec<PlannedWorkloadTask>,
    from: NaiveDate,
    to: NaiveDate,
    working: [bool; 7],
) -> Vec<PlannedWorkloadDay> {
    let mut result = BTreeMap::new();
    tasks.retain(|t| {
        if t.assignee_id == 0 || t.estimate_minutes <= 0 {
            return false;
        }
        let start = t.start_date.parse::<NaiveDate>().ok();
        let due = t.due_date.parse::<NaiveDate>().ok();
        let Some(a) = start.or(due) else { return false };
        let b = due.unwrap_or(a);
        let (first, last) = (a.min(b), a.max(b));
        let len = (last - first).num_days() + 1;
        let n = count(first, len, &working);
        let (days, n) = if n == 0 {
            ([true; 7], len)
        } else {
            (working, n)
        };
        // Allocate over the full task span before clipping to the requested dates.
        let mut index = count(first, (from - first).num_days().max(0), &days);
        let mut used = false;
        for d in from
            .max(first)
            .iter_days()
            .take_while(|d| *d <= last.min(to))
        {
            if !days[d.weekday().num_days_from_monday() as usize] {
                continue;
            }
            let minutes = i64::from(t.estimate_minutes);
            let share = minutes / n + i64::from(index < minutes % n);
            if share == 0 {
                break;
            }
            index += 1;
            used = true;
            let out = result
                .entry((t.assignee_id, d))
                .or_insert_with(|| PlannedWorkloadDay {
                    user_id: t.assignee_id,
                    date: d.to_string(),
                    ..Default::default()
                });
            out.planned_minutes = out.planned_minutes.saturating_add(share as i32);
            out.task_ids.push(t.id);
        }
        used
    });
    result.into_values().collect()
}
