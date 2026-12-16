use chrono::NaiveDateTime;

pub const DEFAULT_SLA_HOURS: i32 = 24;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub id: i64,
    pub business_id: i64,
    pub auto_assign: bool,
    pub sla_hours: i32,
    pub business_hours: String,
    pub notification_email: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsInput {
    pub business_id: i64,
    pub auto_assign: bool,
    pub sla_hours: i32,
    pub business_hours: String,
    pub notification_email: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidSlaHours;
