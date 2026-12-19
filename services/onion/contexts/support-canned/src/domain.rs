use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct CannedResponse {
    pub id: i64,
    pub business_id: i64,
    pub name: String,
    pub body: String,
    pub category: String,
    pub shortcut: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CannedResponseInput {
    pub business_id: i64,
    pub name: String,
    pub body: String,
    pub category: String,
    pub shortcut: String,
}
