use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct InboxItem {
    pub ticket_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub subject: String,
    pub status: String,
    pub priority: String,
    pub channel: String,
    pub last_message: String,
    pub last_message_at: Option<NaiveDateTime>,
    pub message_count: i32,
}
