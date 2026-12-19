use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct ActivityLog {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub app: String,
    pub entity_type: String,
    pub entity_id: i64,
    pub action: String,
    pub description: String,
    pub user_id: i64,
    pub user_name: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ActivityPage {
    pub entries: Vec<ActivityLog>,
    pub total: i64,
}
