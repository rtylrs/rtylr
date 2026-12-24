use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppointmentError {
    TimeSlotUnavailable,
    InvalidStatus,
    InvalidReference,
    NotFound,
    Other(String),
}

impl std::fmt::Display for AppointmentError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TimeSlotUnavailable => write!(formatter, "appointment time slot is unavailable"),
            Self::InvalidStatus => write!(formatter, "invalid appointment status transition"),
            Self::InvalidReference => {
                write!(
                    formatter,
                    "appointment reference is not owned by the business"
                )
            }
            Self::NotFound => write!(formatter, "appointment not found"),
            Self::Other(error) => write!(formatter, "{error}"),
        }
    }
}

impl From<String> for AppointmentError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Appointment {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub service_id: i64,
    pub resource_id: i64,
    pub staff_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub customer_phone: String,
    pub start_time: Option<NaiveDateTime>,
    pub end_time: Option<NaiveDateTime>,
    pub status: String,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct AppointmentInput {
    pub service_id: i64,
    pub resource_id: i64,
    pub staff_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub customer_phone: String,
    pub start_time: String,
    pub end_time: String,
    pub status: String,
    pub notes: String,
    pub marketing_opt_in: bool,
}

pub fn normalize_status(status: &str) -> String {
    status.trim().to_lowercase()
}

pub fn valid_status(status: &str) -> bool {
    matches!(
        status,
        "pending" | "confirmed" | "in_progress" | "completed" | "cancelled" | "no_show"
    )
}

pub fn valid_transition(current: &str, next: &str) -> bool {
    if current == next {
        return true;
    }
    match current {
        "pending" => matches!(next, "confirmed" | "cancelled" | "no_show"),
        "confirmed" => matches!(next, "in_progress" | "cancelled" | "no_show"),
        "in_progress" => matches!(next, "completed" | "cancelled" | "no_show"),
        _ => false,
    }
}
