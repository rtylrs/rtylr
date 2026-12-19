use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComboError {
    NotFound,
    Other(String),
}

impl From<String> for ComboError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Combo {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub price: f64,
    pub items: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ComboInput {
    pub name: String,
    pub description: String,
    pub price: f64,
    pub items: String,
    pub is_active: bool,
}
