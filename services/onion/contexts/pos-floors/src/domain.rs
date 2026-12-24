use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Floor {
    pub id: i64,
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct FloorInput {
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub sort_order: i32,
}

#[derive(Debug, Clone, Default)]
pub struct FloorUpdateInput {
    pub id: i64,
    pub business_id: i64,
    pub name: String,
    pub sort_order: i32,
}
