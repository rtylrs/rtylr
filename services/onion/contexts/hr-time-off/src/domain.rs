use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, Default)]
pub struct TimeOffRequest {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub staff_name: String,
    pub request_type: String,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub days_count: f64,
    pub status: String,
    pub reason: String,
    pub approved_by: i64,
    pub approved_at: Option<NaiveDateTime>,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TimeOffInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub request_type: String,
    pub start_date: String,
    pub end_date: String,
    pub days_count: f64,
    pub reason: String,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct TimeOffApprovalInput {
    pub id: i64,
    pub status: String,
    pub approved_by: i64,
    pub notes: String,
}

#[derive(Debug, Clone, Default)]
pub struct TimeOffRef {
    pub id: i64,
    pub request_type: String,
    pub start_date: String,
    pub end_date: String,
    pub reason: String,
    pub staff_user_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct TimeOffNotice {
    pub business_id: i64,
    pub event: String,
    pub request_id: i64,
    pub actor_id: i64,
    pub request_type: String,
    pub start_date: String,
    pub end_date: String,
    pub reason: String,
    pub needs_action: bool,
    pub recipients: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeOffError {
    NotPending,
    StaffNotFound,
    Other(String),
}

impl std::fmt::Display for TimeOffError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotPending => {
                formatter.write_str("time off request not found or already decided")
            }
            Self::StaffNotFound => formatter.write_str("staff member not found in this business"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for TimeOffError {}

impl From<String> for TimeOffError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

pub const TIME_OFF_REQUESTED: &str = "requested";
pub const TIME_OFF_APPROVED: &str = "approved";
pub const TIME_OFF_REJECTED: &str = "rejected";

pub fn type_label(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "vacation" => "Vacation".to_string(),
        "sick" => "Sick".to_string(),
        "personal" => "Personal".to_string(),
        "unpaid" => "Unpaid".to_string(),
        "bereavement" => "Bereavement".to_string(),
        "other" => "Other".to_string(),
        _ => {
            let mut chars = raw.chars();
            match chars.next() {
                Some(first) => {
                    let mut out = first.to_uppercase().to_string();
                    out.push_str(&chars.as_str().to_lowercase());
                    out
                }
                None => String::new(),
            }
        }
    }
}
