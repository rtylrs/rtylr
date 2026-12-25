use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
pub mod comments;
pub mod cycles;
pub mod fields;
pub mod github;
pub mod github_webhook;
pub mod hierarchy;
pub mod insights;
pub mod links;
pub mod relations;
pub mod releases;
pub mod task_query;
pub mod view_settings;
/// The length of every Work colour column.
pub const MAX_COLOR_CHARS: usize = 20;
pub fn epic_color(value: &str) -> Result<(), &'static str> {
    if value.chars().count() > MAX_COLOR_CHARS {
        return Err("epic_color must be at most 20 characters");
    }
    Ok(())
}
pub fn task_type(value: &str) -> Result<(), &'static str> {
    match value {
        "task" | "bug" | "feature" | "chore" | "spike" | "epic" => Ok(()),
        _ => Err("task_type must be one of task, bug, feature, chore, spike, epic"),
    }
}
pub enum ProjectSetting {
    Visibility(String),
    Developer(bool),
    Points(String),
}
pub mod planning;
pub mod statuses;
pub fn clocked(start: &str, end: &str, pause: i32) -> i32 {
    fn clock(s: &str) -> Option<i32> {
        let [a, b, b':', c, d] = *s.as_bytes() else {
            return None;
        };
        if ![a, b, c, d].iter().all(u8::is_ascii_digit) {
            return None;
        }
        let h = (a - b'0') * 10 + (b - b'0');
        let m = (c - b'0') * 10 + (d - b'0');
        (h < 24 && m < 60).then_some(i32::from(h) * 60 + i32::from(m))
    }
    match (clock(start), clock(end)) {
        (Some(a), Some(b)) => (b - a).rem_euclid(1440).wrapping_sub(pause).max(0),
        _ => 0,
    }
}
pub enum LineChange {
    Create(i64, String, crate::time::UpdateWorkDayLineRequest),
    Edit(i64, crate::time::UpdateWorkDayLineRequest),
    Remove(i64),
}
#[derive(Debug)]
pub enum DayError {
    Missing,
    MissingLine,
    Locked,
    Denied,
    Database(sqlx::Error),
}
impl From<sqlx::Error> for DayError {
    fn from(e: sqlx::Error) -> Self {
        Self::Database(e)
    }
}
#[derive(Clone, Copy)]
pub struct Caller {
    pub business: i64,
    pub user: i64,
    pub admin: bool,
    pub team: bool,
}
pub fn valid_mode(s: &str) -> bool {
    matches!(s, "onsite" | "hybrid" | "remote")
}
pub fn filters(raw: &str, modern: bool) -> String {
    let fallback = if modern { "null" } else { "{}" };
    let Ok(map) =
        serde_json::from_str::<std::collections::BTreeMap<String, serde_json::Value>>(raw)
    else {
        return fallback.into();
    };
    onion_platform::json::encode_go_json(&map)
        .ok()
        .and_then(|v| String::from_utf8(v).ok())
        .map(|v| v.trim_end().into())
        .unwrap_or_else(|| fallback.into())
}
pub fn task_initials(name: &str) -> String {
    name.split([' ', '\t'])
        .filter_map(|s| s.chars().next())
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let Some(first) = words.next() else {
        return String::new();
    };
    let letters = if let Some(last) = words.next_back() {
        first
            .chars()
            .take(1)
            .chain(last.chars().take(1))
            .collect::<String>()
    } else {
        first.chars().take(2).collect()
    };
    letters.to_uppercase()
}
#[derive(Debug)]
pub enum TypeError {
    MissingParent,
    TooDeep,
    Database,
}
impl From<sqlx::Error> for TypeError {
    fn from(_: sqlx::Error) -> Self {
        Self::Database
    }
}
pub struct Page {
    pub page: i32,
    pub limit: i32,
}
impl Page {
    pub fn new(page: i32, limit: i32) -> Self {
        Self {
            page: page.max(1),
            limit: if limit <= 0 { 50 } else { limit.min(500) },
        }
    }
    pub fn offset(&self) -> i64 {
        i64::from(self.page - 1) * i64::from(self.limit)
    }
    pub fn response(&self, total: i64, returned: usize) -> PaginationResponse {
        PaginationResponse {
            page: self.page,
            limit: self.limit,
            total: total as i32,
            total_pages: ((total + i64::from(self.limit) - 1) / i64::from(self.limit)) as i32,
            has_prev: self.page > 1,
            has_next: self.offset() + (returned as i64) < total,
        }
    }
}
pub fn role(value: &str) -> Option<&'static str> {
    match value {
        "manager" | "admin" => Some("admin"),
        "member" => Some("member"),
        "viewer" => Some("viewer"),
        _ => None,
    }
}
#[derive(Debug, PartialEq)]
pub enum LabelChange {
    Denied,
    Unknown,
    Refused,
    Unchanged,
    Updated(Option<i64>),
}
pub enum Change {
    Add(&'static str),
    Update(&'static str),
    Remove,
}
