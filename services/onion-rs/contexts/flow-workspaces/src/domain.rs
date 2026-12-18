use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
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
