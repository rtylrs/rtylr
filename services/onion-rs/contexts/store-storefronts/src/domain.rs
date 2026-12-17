use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorefrontError {
    ThemeNotFound,
    Other(String),
}

impl From<String> for StorefrontError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Storefront {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub domain: String,
    pub logo_url: String,
    pub theme_id: i64,
    pub is_published: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StorefrontInput {
    pub name: String,
    pub domain: String,
    pub logo_url: String,
    pub theme_id: i64,
    pub is_published: bool,
}
