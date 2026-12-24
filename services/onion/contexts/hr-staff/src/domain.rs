use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, Default)]
pub struct Staff {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub user_id: i64,
    pub department_id: i64,
    pub manager_staff_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub role: String,
    pub employment_type: String,
    pub status: String,
    pub salary: f64,
    pub hourly_rate: f64,
    pub overtime_rate: f64,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub address: String,
    pub emergency_contact_name: String,
    pub emergency_contact_phone: String,
    pub apps: String,
    pub notes: String,
    pub photo_url: String,
    pub bio: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StaffInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub user_id: i64,
    pub department_id: i64,
    pub manager_staff_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub role: String,
    pub employment_type: String,
    pub status: String,
    pub salary: f64,
    pub hourly_rate: f64,
    pub overtime_rate: f64,
    pub start_date: String,
    pub end_date: String,
    pub address: String,
    pub emergency_contact_name: String,
    pub emergency_contact_phone: String,
    pub apps: String,
    pub notes: String,
    pub photo_url: String,
    pub bio: String,
}

#[derive(Debug, Clone, Default)]
pub struct StaffUpdateInput {
    pub id: i64,
    pub department_id: i64,
    pub manager_staff_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub role: String,
    pub employment_type: String,
    pub status: String,
    pub salary: f64,
    pub hourly_rate: f64,
    pub overtime_rate: f64,
    pub end_date: String,
    pub address: String,
    pub emergency_contact_name: String,
    pub emergency_contact_phone: String,
    pub apps: String,
    pub notes: String,
    pub photo_url: String,
    pub bio: String,
}

#[derive(Debug, Clone, Default)]
pub struct SelfContact {
    pub has_record: bool,
    pub phone: String,
    pub address: String,
    pub emergency_contact_name: String,
    pub emergency_contact_phone: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StaffError {
    NotFound,
    Other(String),
}

impl std::fmt::Display for StaffError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("staff not found"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for StaffError {}

impl From<String> for StaffError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}
