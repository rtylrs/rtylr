//! Sales: leads to qualify, deals in pipelines, the tasks that drive both and
//! the contracts deals close into. Pure model helpers live here (port of
//! `features/sales/data/model.ts`).

pub mod activity;
pub mod api;
pub mod call;
pub mod common;
pub mod contracts;
pub mod deal_detail;
pub mod deals;
pub mod lead_detail;
pub mod lead_import;
pub mod leads;
pub mod pipelines;
pub mod tasks;

pub const LEAD_STATUSES: &[&str] = &[
    "new",
    "attempting",
    "connected",
    "nurture",
    "qualified",
    "disqualified",
];
/// Statuses of leads still being prospected.
pub const WORKING_STATUSES: &[&str] = &["new", "attempting", "connected", "nurture"];
pub const CALL_OUTCOMES: &[&str] = &[
    "connected",
    "no_answer",
    "voicemail",
    "busy",
    "wrong_number",
    "callback",
    "meeting_booked",
    "not_interested",
];
/// Outcomes where the person picked up.
pub const REACHED_OUTCOMES: &[&str] =
    &["connected", "callback", "meeting_booked", "not_interested"];
pub const ACTIVITY_TYPES: &[&str] = &["call", "email", "meeting", "sms", "note"];
pub const TASK_TYPES: &[&str] = &["call", "email", "meeting", "todo"];
pub const BILLINGS: &[&str] = &["one_time", "monthly", "yearly"];
pub const LEAD_SORTS: &[&str] = &["newest", "follow_up", "recent_activity", "company"];
pub const DEAL_SORTS: &[&str] = &["newest", "close_date", "value"];
pub const FOLLOW_UP_WINDOWS: &[&str] =
    &["overdue", "today", "due", "upcoming", "scheduled", "none"];
pub const DEAL_STATUSES: &[&str] = &["open", "won", "lost"];

/// The `assigned_to` value for a rep filter: "all" is no filter and
/// "unassigned" is "0".
pub fn rep_filter_param(filter: &str) -> String {
    match filter {
        "all" | "" => String::new(),
        "unassigned" => "0".into(),
        id => id.into(),
    }
}

pub fn person_name(first: &str, last: &str) -> String {
    [first.trim(), last.trim()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a lead is called in lists: the company, else the person.
pub fn lead_title(lead: &api::Lead) -> String {
    let company = lead.company_name.trim();
    if !company.is_empty() {
        return company.into();
    }
    let person = person_name(&lead.first_name, &lead.last_name);
    if person.is_empty() {
        "—".into()
    } else {
        person
    }
}

pub fn today_iso() -> String {
    rtylr_core::format::today().to_string()
}

pub fn add_days_iso(days: i64) -> String {
    let today = rtylr_core::format::today();
    today
        .checked_add(jiff::Span::new().days(days))
        .unwrap_or(today)
        .to_string()
}

/// The caller's offset from UTC in minutes, east positive.
pub fn utc_offset_minutes() -> i32 {
    jiff::Zoned::now().offset().seconds() / 60
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DueState {
    Overdue,
    Today,
    Upcoming,
}

pub fn due_state(date: &str, today: &str) -> Option<DueState> {
    if date.is_empty() {
        return None;
    }
    Some(match date.cmp(today) {
        std::cmp::Ordering::Less => DueState::Overdue,
        std::cmp::Ordering::Equal => DueState::Today,
        std::cmp::Ordering::Greater => DueState::Upcoming,
    })
}

/// Unix seconds from the API as an RFC 3339 timestamp for `format::date*`.
pub fn timestamp_of(seconds: &str) -> Option<String> {
    let secs: i64 = seconds.trim().parse().ok().filter(|s| *s > 0)?;
    jiff::Timestamp::from_second(secs)
        .ok()
        .map(|t| t.to_string())
}

pub fn date_of(seconds: &str) -> String {
    timestamp_of(seconds)
        .map(|t| rtylr_core::format::date(&t))
        .unwrap_or_else(|| "—".into())
}

pub fn date_time_of(seconds: &str) -> String {
    timestamp_of(seconds)
        .map(|t| rtylr_core::format::date_time(&t))
        .unwrap_or_else(|| "—".into())
}

/// "3 days ago" style text for unix seconds, using the shared relative keys.
pub fn relative_of(seconds: &str) -> String {
    let Some(secs) = seconds.trim().parse::<i64>().ok().filter(|s| *s > 0) else {
        return "—".into();
    };
    let now = jiff::Timestamp::now().as_second();
    let diff = now - secs;
    let (n, unit) = match diff.abs() {
        d if d >= 365 * 86400 => (d / (365 * 86400), "years"),
        d if d >= 30 * 86400 => (d / (30 * 86400), "months"),
        d if d >= 7 * 86400 => (d / (7 * 86400), "weeks"),
        d if d >= 86400 => (d / 86400, "days"),
        d if d >= 3600 => (d / 3600, "hours"),
        d => (d / 60, "minutes"),
    };
    if n == 0 {
        return rtylr_core::t("desktopCrm.time.justNow");
    }
    let key = if diff >= 0 {
        format!("desktopCrm.time.{unit}Ago")
    } else {
        format!("desktopCrm.time.{unit}In")
    };
    rtylr_core::t_count(&key, n, &[])
}

pub fn is_closed(deal: &api::Deal) -> bool {
    deal.status == "won" || deal.status == "lost"
}

pub fn open_stages(p: &api::Pipeline) -> Vec<api::Stage> {
    p.stages
        .iter()
        .filter(|s| s.kind == "open")
        .cloned()
        .collect()
}

pub fn stage_name(p: Option<&api::Pipeline>, id: &str) -> String {
    p.and_then(|p| p.stages.iter().find(|s| s.id == id))
        .map(|s| s.name.clone())
        .unwrap_or_default()
}

/// A decimal amount typed by the user: digits with up to two decimals.
pub fn valid_amount(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() {
        return true;
    }
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    !int.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.len() <= 2
        && frac.chars().all(|c| c.is_ascii_digit())
        && !(v.contains('.') && frac.is_empty())
}

#[cfg(test)]
mod tests {
    use super::{due_state, lead_title, rep_filter_param, valid_amount, DueState};

    #[test]
    fn rep_filters_map_to_assignee_params() {
        assert_eq!(rep_filter_param("all"), "");
        assert_eq!(rep_filter_param("unassigned"), "0");
        assert_eq!(rep_filter_param("42"), "42");
    }

    #[test]
    fn due_dates_compare_as_calendar_days() {
        assert_eq!(
            due_state("2026-01-01", "2026-01-02"),
            Some(DueState::Overdue)
        );
        assert_eq!(due_state("2026-01-02", "2026-01-02"), Some(DueState::Today));
        assert_eq!(
            due_state("2026-02-01", "2026-01-02"),
            Some(DueState::Upcoming)
        );
        assert_eq!(due_state("", "2026-01-02"), None);
    }

    #[test]
    fn lead_title_prefers_company_then_person() {
        let mut lead = super::api::Lead {
            first_name: "Ada".into(),
            ..Default::default()
        };
        assert_eq!(lead_title(&lead), "Ada");
        lead.company_name = "Acme".into();
        assert_eq!(lead_title(&lead), "Acme");
        assert_eq!(lead_title(&Default::default()), "—");
    }

    #[test]
    fn amounts_allow_two_decimals() {
        assert!(valid_amount("1500"));
        assert!(valid_amount("12.50"));
        assert!(valid_amount(""));
        assert!(!valid_amount("1.234"));
        assert!(!valid_amount("1."));
        assert!(!valid_amount("-3"));
    }
}
