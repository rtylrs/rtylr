use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub default_consent: bool,
    pub from_email: String,
    pub from_name: String,
    pub sms_sender_id: String,
    pub timezone: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub default_consent: bool,
    pub from_email: String,
    pub from_name: String,
    pub sms_sender_id: String,
    pub timezone: String,
}
