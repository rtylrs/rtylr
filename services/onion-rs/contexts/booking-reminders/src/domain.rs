use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Reminder {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub appointment_id: i64,
    pub reminder_type: String,
    pub scheduled_at: Option<NaiveDateTime>,
    pub sent_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ReminderInput {
    pub appointment_id: i64,
    pub reminder_type: String,
    pub scheduled_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateReminderError {
    AppointmentNotFound,
    Invalid,
}
