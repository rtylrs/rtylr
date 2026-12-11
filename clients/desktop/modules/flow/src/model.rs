//! Pure task logic shared by Flow screens: priorities, built-in statuses,
//! urgency buckets, triage/focus selection, grouping and time totals. Ports of
//! the web's `myTasksBuckets.ts`, `TeamTasks.tsx`, `Triage.tsx`,
//! `FocusToday.tsx` and `taskGroups.ts`.

use jiff::civil::Date;
use rtylr_api::contracts::flow::task::v2::FlowTask;
use std::collections::BTreeMap;

pub type Task = FlowTask;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    Urgent,
    High,
    Medium,
    Low,
    None,
}

impl Priority {
    pub const ALL: [Priority; 5] = [
        Priority::Urgent,
        Priority::High,
        Priority::Medium,
        Priority::Low,
        Priority::None,
    ];

    /// `none`, empty and the UI's `no_priority` all mean no priority.
    pub fn parse(raw: &str) -> Self {
        match raw {
            "urgent" => Self::Urgent,
            "high" => Self::High,
            "medium" => Self::Medium,
            "low" => Self::Low,
            _ => Self::None,
        }
    }

    /// The value `flow_tasks.priority` accepts.
    pub fn wire(self) -> &'static str {
        match self {
            Self::Urgent => "urgent",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
            Self::None => "none",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Urgent => "flowPriority.urgent",
            Self::High => "flowPriority.high",
            Self::Medium => "flowPriority.medium",
            Self::Low => "flowPriority.low",
            Self::None => "flowPriority.noPriority",
        }
    }
}

/// The built-in task statuses, in board order.
pub const STATUSES: [&str; 6] = [
    "backlog",
    "todo",
    "in_progress",
    "in_review",
    "done",
    "cancelled",
];

pub fn status_label_key(status: &str) -> &'static str {
    match status {
        "backlog" => "flowStatus.backlog",
        "in_progress" => "flowStatus.inProgress",
        "in_review" => "flowStatus.inReview",
        "done" => "flowStatus.done",
        "cancelled" => "flowStatus.cancelled",
        _ => "flowStatus.todo",
    }
}

pub fn is_closed(task: &Task) -> bool {
    task.status == "done" || task.status == "cancelled"
}

/// `YYYY-MM-DD` of a due/start value that may carry a time part.
pub fn day_of(raw: Option<&str>) -> Option<&str> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    Some(raw.split('T').next().unwrap_or(raw))
}

pub fn parse_day(raw: Option<&str>) -> Option<Date> {
    day_of(raw).and_then(|d| d.parse().ok())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Bucket {
    Late,
    Today,
    ThisWeek,
    Later,
    NoDate,
}

impl Bucket {
    pub const ORDER: [Bucket; 5] = [
        Bucket::Late,
        Bucket::Today,
        Bucket::ThisWeek,
        Bucket::Later,
        Bucket::NoDate,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Late => "flow.myIssues.buckets.late",
            Self::Today => "flow.myIssues.buckets.today",
            Self::ThisWeek => "flow.myIssues.buckets.thisWeek",
            Self::Later => "flow.myIssues.buckets.later",
            Self::NoDate => "flow.myIssues.buckets.noDate",
        }
    }

    pub fn collapsed_by_default(self) -> bool {
        self == Self::NoDate
    }
}

/// Urgency bucket of a due date, compared as calendar days.
pub fn bucket_for(due: Option<&str>, today: Date) -> Bucket {
    let Some(day) = day_of(due) else {
        return Bucket::NoDate;
    };
    let Ok(due) = day.parse::<Date>() else {
        return Bucket::NoDate;
    };
    if due < today {
        Bucket::Late
    } else if due == today {
        Bucket::Today
    } else if today
        .checked_add(jiff::Span::new().days(7))
        .is_ok_and(|limit| due <= limit)
    {
        Bucket::ThisWeek
    } else {
        Bucket::Later
    }
}

/// Open tasks by urgency bucket (empty buckets dropped) and the closed ones.
pub fn group_my_tasks<'a>(
    tasks: &[&'a Task],
    today: Date,
) -> (Vec<(Bucket, Vec<&'a Task>)>, Vec<&'a Task>) {
    let mut open: BTreeMap<usize, Vec<&Task>> = BTreeMap::new();
    let mut closed = Vec::new();
    for task in tasks {
        if is_closed(task) {
            closed.push(*task);
            continue;
        }
        let b = bucket_for(task.due_date.as_deref(), today);
        let ix = Bucket::ORDER.iter().position(|x| *x == b).unwrap_or(4);
        open.entry(ix).or_default().push(*task);
    }
    (
        open.into_iter()
            .map(|(ix, v)| (Bucket::ORDER[ix], v))
            .collect(),
        closed,
    )
}

/// Text, status and priority filters a list screen applies on top of its
/// "show completed" toggle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskFilter {
    pub query: String,
    pub statuses: Vec<String>,
    pub priorities: Vec<Priority>,
    pub show_completed: bool,
}

impl TaskFilter {
    /// Closed work stays out unless asked for, or filtered on explicitly.
    pub fn includes_closed(&self) -> bool {
        self.show_completed
            || self
                .statuses
                .iter()
                .any(|s| s == "done" || s == "cancelled")
    }

    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty() || !self.statuses.is_empty() || !self.priorities.is_empty()
    }

    pub fn matches(&self, task: &Task) -> bool {
        if task.archived || (!self.includes_closed() && is_closed(task)) {
            return false;
        }
        if !self.statuses.is_empty() && !self.statuses.iter().any(|s| *s == task.status) {
            return false;
        }
        if !self.priorities.is_empty()
            && !self.priorities.contains(&Priority::parse(&task.priority))
        {
            return false;
        }
        let q = self.query.trim().to_lowercase();
        q.is_empty()
            || task.title.to_lowercase().contains(&q)
            || task.identifier.to_lowercase().contains(&q)
            || task.project_name.to_lowercase().contains(&q)
    }

    pub fn toggle_status(&mut self, status: &str) {
        if let Some(i) = self.statuses.iter().position(|s| s == status) {
            self.statuses.remove(i);
        } else {
            self.statuses.push(status.to_string());
        }
    }

    pub fn toggle_priority(&mut self, p: Priority) {
        if let Some(i) = self.priorities.iter().position(|x| *x == p) {
            self.priorities.remove(i);
        } else {
            self.priorities.push(p);
        }
    }
}

/// Open tasks that are missing a priority or a due date, or still in backlog.
pub fn needs_triage(task: &Task) -> bool {
    !task.archived
        && !is_closed(task)
        && (Priority::parse(&task.priority) == Priority::None
            || day_of(task.due_date.as_deref()).is_none()
            || task.status == "backlog")
}

fn is_mine(task: &Task, me: Option<i64>) -> bool {
    me.is_some_and(|me| task.assignee_id.is_some_and(|a| a.0 == me))
}

/// Today's focus: my open tasks that are pinned or due today, pinned first.
pub fn focus_today<'a>(
    tasks: &'a [Task],
    me: Option<i64>,
    today: Date,
) -> (Vec<&'a Task>, Vec<&'a Task>) {
    let mut list: Vec<&Task> = tasks
        .iter()
        .filter(|t| {
            !t.archived
                && !is_closed(t)
                && is_mine(t, me)
                && (t.focus_pin || parse_day(t.due_date.as_deref()) == Some(today))
        })
        .collect();
    list.sort_by(|a, b| {
        (!a.focus_pin, day_of(a.due_date.as_deref()).unwrap_or(""))
            .cmp(&(!b.focus_pin, day_of(b.due_date.as_deref()).unwrap_or("")))
    });
    list.into_iter().partition(|t| t.focus_pin)
}

pub fn backlog_count(tasks: &[Task], me: Option<i64>) -> usize {
    tasks
        .iter()
        .filter(|t| !t.archived && t.status == "backlog" && is_mine(t, me))
        .count()
}

/// Earliest due first, undated last, then by priority.
pub fn by_urgency(a: &Task, b: &Task) -> std::cmp::Ordering {
    let da = day_of(a.due_date.as_deref());
    let db = day_of(b.due_date.as_deref());
    match (da, db) {
        (Some(x), Some(y)) if x != y => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        _ => Priority::parse(&a.priority).cmp(&Priority::parse(&b.priority)),
    }
}

/// One section per assignee for Team tasks: the current user first, the rest
/// by name, Unassigned (id 0) last. Empty sections are dropped.
pub fn sections_by_person<'a>(
    tasks: &[&'a Task],
    me: Option<i64>,
) -> Vec<(i64, String, Vec<&'a Task>)> {
    let mut people: Vec<(i64, String)> = Vec::new();
    for t in tasks {
        if let Some(id) = t.assignee_id.map(|a| a.0).filter(|id| *id != 0) {
            if !people.iter().any(|(p, _)| *p == id) {
                let name = if t.assignee_name.is_empty() {
                    id.to_string()
                } else {
                    t.assignee_name.clone()
                };
                people.push((id, name));
            }
        }
    }
    people.sort_by(|a, b| match (Some(a.0) == me, Some(b.0) == me) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.1.to_lowercase().cmp(&b.1.to_lowercase()),
    });
    people.push((0, String::new()));
    people
        .into_iter()
        .map(|(id, name)| {
            let mut list: Vec<&Task> = tasks
                .iter()
                .copied()
                .filter(|t| t.assignee_id.map(|a| a.0).unwrap_or(0) == id)
                .collect();
            list.sort_by(|a, b| by_urgency(a, b));
            (id, name, list)
        })
        .filter(|(_, _, l)| !l.is_empty())
        .collect()
}

/// A board column: either a project status (custom statuses) or a built-in
/// status string.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub key: String,
    pub status_id: Option<i64>,
    pub name: String,
    pub color: String,
    pub bucket: String,
}

/// Places tasks into columns. A task with a `status_id` goes to that status;
/// otherwise its built-in status picks the first column of the same legacy
/// status (or bucket). Tasks that fit nowhere land in the first column so
/// nothing silently disappears.
pub fn group_into_columns<'a>(columns: &[Column], tasks: &[&'a Task]) -> Vec<Vec<&'a Task>> {
    let mut out: Vec<Vec<&Task>> = vec![Vec::new(); columns.len()];
    if columns.is_empty() {
        return out;
    }
    for t in tasks {
        let by_id = t
            .status_id
            .and_then(|sid| columns.iter().position(|c| c.status_id == Some(sid.0)));
        let ix = by_id
            .or_else(|| columns.iter().position(|c| c.key == t.status))
            .or_else(|| {
                columns
                    .iter()
                    .position(|c| c.bucket == legacy_bucket(&t.status))
            })
            .unwrap_or(0);
        out[ix].push(*t);
    }
    for col in &mut out {
        col.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.id.cmp(&b.id)));
    }
    out
}

/// The status bucket a built-in status belongs to.
pub fn legacy_bucket(status: &str) -> &'static str {
    match status {
        "backlog" => "backlog",
        "done" => "done",
        "cancelled" => "cancelled",
        _ => "active",
    }
}

/// `90` → `1h 30m`, `45` → `45m`, `120` → `2h`.
pub fn format_minutes(minutes: i64) -> String {
    let m = minutes.max(0);
    match (m / 60, m % 60) {
        (0, r) => format!("{r}m"),
        (h, 0) => format!("{h}h"),
        (h, r) => format!("{h}h {r}m"),
    }
}

/// Parses `1h 30m`, `1.5h`, `90m` or a bare number of minutes.
pub fn parse_duration(raw: &str) -> Option<i64> {
    let s = raw.trim().to_lowercase().replace(' ', "");
    if s.is_empty() {
        return None;
    }
    if let Ok(n) = s.parse::<i64>() {
        return (n > 0).then_some(n);
    }
    let mut total = 0f64;
    let mut num = String::new();
    let mut seen_unit = false;
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' || c == ',' {
            num.push(if c == ',' { '.' } else { c });
            continue;
        }
        let value: f64 = num.parse().ok()?;
        num.clear();
        total += match c {
            'h' => value * 60.0,
            'm' => value,
            _ => return None,
        };
        seen_unit = true;
    }
    if !num.is_empty() {
        if !seen_unit {
            return None;
        }
        total += num.parse::<f64>().ok()?;
    }
    let minutes = total.round() as i64;
    (minutes > 0).then_some(minutes)
}

/// Monday-to-Sunday week containing `day`.
pub fn week_of(day: Date) -> (Date, Date) {
    let offset = day.weekday().to_monday_zero_offset() as i64;
    let start = day
        .checked_sub(jiff::Span::new().days(offset))
        .unwrap_or(day);
    let end = start
        .checked_add(jiff::Span::new().days(6))
        .unwrap_or(start);
    (start, end)
}

pub fn sum_minutes<I: IntoIterator<Item = i64>>(items: I) -> i64 {
    items.into_iter().filter(|m| *m > 0).sum()
}

pub fn initials(name: &str) -> String {
    let mut parts = name.split_whitespace();
    let first = parts.next().and_then(|p| p.chars().next());
    let last = parts.last().and_then(|p| p.chars().next());
    first
        .into_iter()
        .chain(last)
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        bucket_for, by_urgency, focus_today, format_minutes, group_into_columns, group_my_tasks,
        needs_triage, parse_duration, sections_by_person, week_of, Bucket, Column, Priority, Task,
        TaskFilter,
    };
    use jiff::civil::date;
    use rtylr_api::Int64;

    fn task(
        id: i64,
        status: &str,
        priority: &str,
        due: Option<&str>,
        assignee: Option<i64>,
    ) -> Task {
        Task {
            id: Int64(id),
            title: format!("Task {id}"),
            status: status.into(),
            priority: priority.into(),
            due_date: due.map(str::to_string),
            assignee_id: assignee.map(Int64),
            assignee_name: assignee.map(|a| format!("P{a}")).unwrap_or_default(),
            ..Default::default()
        }
    }

    #[test]
    fn buckets_compare_calendar_days() {
        let today = date(2026, 3, 10);
        assert_eq!(
            bucket_for(Some("2026-03-09T23:00:00Z"), today),
            Bucket::Late
        );
        assert_eq!(bucket_for(Some("2026-03-10"), today), Bucket::Today);
        assert_eq!(bucket_for(Some("2026-03-17"), today), Bucket::ThisWeek);
        assert_eq!(bucket_for(Some("2026-03-18"), today), Bucket::Later);
        assert_eq!(bucket_for(Some(""), today), Bucket::NoDate);
        assert_eq!(bucket_for(None, today), Bucket::NoDate);
    }

    #[test]
    fn my_tasks_split_open_by_urgency_and_closed_apart() {
        let today = date(2026, 3, 10);
        let tasks = [
            task(1, "todo", "high", Some("2026-03-01"), None),
            task(2, "done", "high", Some("2026-03-01"), None),
            task(3, "todo", "low", None, None),
        ];
        let refs: Vec<&Task> = tasks.iter().collect();
        let (open, closed) = group_my_tasks(&refs, today);
        assert_eq!(
            open.iter().map(|(b, _)| *b).collect::<Vec<_>>(),
            vec![Bucket::Late, Bucket::NoDate]
        );
        assert_eq!(closed.len(), 1);
    }

    #[test]
    fn filter_hides_closed_unless_asked() {
        let done = task(1, "done", "low", None, None);
        let mut f = TaskFilter::default();
        assert!(!f.matches(&done));
        f.toggle_status("done");
        assert!(f.matches(&done));
        let mut f = TaskFilter {
            query: "task 1".into(),
            ..Default::default()
        };
        assert!(!f.matches(&done));
        f.show_completed = true;
        assert!(f.matches(&done));
        f.toggle_priority(Priority::High);
        assert!(!f.matches(&done));
    }

    #[test]
    fn triage_wants_missing_priority_or_date_or_backlog() {
        assert!(needs_triage(&task(
            1,
            "todo",
            "none",
            Some("2026-01-01"),
            None
        )));
        assert!(needs_triage(&task(1, "todo", "high", None, None)));
        assert!(needs_triage(&task(
            1,
            "backlog",
            "high",
            Some("2026-01-01"),
            None
        )));
        assert!(!needs_triage(&task(
            1,
            "todo",
            "high",
            Some("2026-01-01"),
            None
        )));
        assert!(!needs_triage(&task(1, "done", "none", None, None)));
    }

    #[test]
    fn focus_lists_my_pinned_then_due_today() {
        let today = date(2026, 3, 10);
        let mut pinned = task(1, "todo", "low", None, Some(7));
        pinned.focus_pin = true;
        let tasks = vec![
            pinned,
            task(2, "todo", "low", Some("2026-03-10"), Some(7)),
            task(3, "todo", "low", Some("2026-03-10"), Some(8)),
            task(4, "done", "low", Some("2026-03-10"), Some(7)),
        ];
        let (p, d) = focus_today(&tasks, Some(7), today);
        assert_eq!(p.iter().map(|t| t.id.0).collect::<Vec<_>>(), vec![1]);
        assert_eq!(d.iter().map(|t| t.id.0).collect::<Vec<_>>(), vec![2]);
        assert!(focus_today(&tasks, None, today).0.is_empty());
    }

    #[test]
    fn team_sections_put_me_first_and_unassigned_last() {
        let tasks = [
            task(1, "todo", "low", None, Some(9)),
            task(2, "todo", "low", None, None),
            task(3, "todo", "low", Some("2026-01-01"), Some(7)),
            task(4, "todo", "urgent", None, Some(7)),
        ];
        let refs: Vec<&Task> = tasks.iter().collect();
        let s = sections_by_person(&refs, Some(7));
        assert_eq!(s.iter().map(|x| x.0).collect::<Vec<_>>(), vec![7, 9, 0]);
        assert_eq!(
            s[0].2.iter().map(|t| t.id.0).collect::<Vec<_>>(),
            vec![3, 4]
        );
        assert_eq!(by_urgency(&tasks[3], &tasks[1]), std::cmp::Ordering::Less);
    }

    #[test]
    fn columns_prefer_status_id_then_legacy_status() {
        let cols = vec![
            Column {
                key: "s1".into(),
                status_id: Some(1),
                name: "Open".into(),
                color: String::new(),
                bucket: "active".into(),
            },
            Column {
                key: "s2".into(),
                status_id: Some(2),
                name: "Shipped".into(),
                color: String::new(),
                bucket: "done".into(),
            },
        ];
        let mut a = task(1, "todo", "low", None, None);
        a.status_id = Some(Int64(2));
        let b = task(2, "done", "low", None, None);
        let c = task(3, "todo", "low", None, None);
        let grouped = group_into_columns(&cols, &[&a, &b, &c]);
        assert_eq!(
            grouped[0].iter().map(|t| t.id.0).collect::<Vec<_>>(),
            vec![3]
        );
        assert_eq!(
            grouped[1].iter().map(|t| t.id.0).collect::<Vec<_>>(),
            vec![1, 2]
        );
    }

    #[test]
    fn durations_round_trip() {
        assert_eq!(format_minutes(90), "1h 30m");
        assert_eq!(format_minutes(120), "2h");
        assert_eq!(format_minutes(5), "5m");
        assert_eq!(parse_duration("1h 30m"), Some(90));
        assert_eq!(parse_duration("1.5h"), Some(90));
        assert_eq!(parse_duration("45"), Some(45));
        assert_eq!(parse_duration("2x"), None);
        assert_eq!(parse_duration("0"), None);
    }

    #[test]
    fn week_runs_monday_to_sunday() {
        assert_eq!(
            week_of(date(2026, 3, 11)),
            (date(2026, 3, 9), date(2026, 3, 15))
        );
        assert_eq!(
            week_of(date(2026, 3, 9)),
            (date(2026, 3, 9), date(2026, 3, 15))
        );
    }
}
