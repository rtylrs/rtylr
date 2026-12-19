use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TicketError {
    NotFound,
    Other(String),
}

impl From<String> for TicketError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Ticket {
    pub id: i64,
    pub business_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub subject: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: Option<i64>,
    pub channel: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TicketInput {
    pub business_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub subject: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: Option<i64>,
    pub channel: String,
}

#[derive(Debug, Clone, Default)]
pub struct TicketUpdateInput {
    pub business_id: i64,
    pub id: i64,
    pub subject: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: Option<i64>,
    pub channel: String,
}

#[derive(Debug, Clone, Default)]
pub struct Message {
    pub id: i64,
    pub ticket_id: i64,
    pub sender_type: String,
    pub sender_name: String,
    pub body: String,
    pub is_internal: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct MessageInput {
    pub ticket_id: i64,
    pub sender_type: String,
    pub sender_name: String,
    pub body: String,
    pub is_internal: bool,
}
