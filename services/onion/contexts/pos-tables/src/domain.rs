use chrono::NaiveDateTime;

pub const VALID_TABLE_STATUSES: [&str; 4] = ["available", "occupied", "reserved", "cleaning"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableError {
    NotFound,
    LocationNotFound,
    Other(String),
}

impl From<String> for TableError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Table {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: Option<i64>,
    pub label: String,
    pub seats: i32,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TableInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: Option<i64>,
    pub label: String,
    pub seats: i32,
}

#[derive(Debug, Clone, Default)]
pub struct TableUpdateInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub location_id: Option<i64>,
    pub label: String,
    pub seats: i32,
    pub status: String,
}

pub fn valid_table_status(status: &str) -> bool {
    VALID_TABLE_STATUSES.contains(&status)
}
