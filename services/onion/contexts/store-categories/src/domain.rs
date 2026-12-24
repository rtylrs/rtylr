use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct StoreCategory {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub slug: String,
    pub description: String,
    pub image_url: String,
    pub parent_id: i64,
    pub sort_order: i64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreCategoryInput {
    pub name: String,
    pub slug: String,
    pub description: String,
    pub image_url: String,
    pub parent_id: i64,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreCategoryError {
    ParentNotFound,
    Other(String),
}

impl StoreCategoryError {
    pub fn other(error: impl ToString) -> Self {
        Self::Other(error.to_string())
    }
}
