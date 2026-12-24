use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct StoreProduct {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub product_id: i64,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub images: String,
    pub price: f64,
    pub compare_at_price: f64,
    pub is_published: bool,
    pub sort_order: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreProductInput {
    pub product_id: i64,
    pub title: String,
    pub slug: String,
    pub description: String,
    pub images: String,
    pub price: f64,
    pub compare_at_price: f64,
    pub is_published: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreProductError {
    InvalidPrice,
    NotFound,
    Other(String),
}

impl StoreProductError {
    pub fn other(error: impl ToString) -> Self {
        Self::Other(error.to_string())
    }
}
