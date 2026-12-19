use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModifierError {
    NotFound,
    Other(String),
}

impl From<String> for ModifierError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Modifier {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub price_delta_cents: i64,
    pub group_name: String,
    pub is_required: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ModifierInput {
    pub name: String,
    pub price_delta: f64,
    pub group_name: String,
    pub is_required: bool,
}
