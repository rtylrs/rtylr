use chrono::NaiveDateTime;

pub const BRAND_NOT_FOUND: &str = "brand not found";

#[derive(Debug, Clone, Default)]
pub struct Brand {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub logo_url: String,
    pub description: String,
    pub product_count: i64,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BrandInput {
    pub name: String,
    pub logo_url: String,
    pub description: String,
}
