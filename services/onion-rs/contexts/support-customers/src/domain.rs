use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomerError {
    NotFound,
    Other(String),
}

impl From<String> for CustomerError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Customer {
    pub id: i64,
    pub business_id: i64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub total_tickets: i32,
    pub last_ticket_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}
