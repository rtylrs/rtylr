use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Resource {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub resource_type: String,
    pub capacity: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ResourceInput {
    pub name: String,
    pub resource_type: String,
    pub capacity: i32,
    pub is_active: bool,
}
