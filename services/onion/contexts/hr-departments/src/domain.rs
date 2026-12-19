use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Department {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub manager_staff_id: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct DepartmentInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub manager_staff_id: i64,
}
