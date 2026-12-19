use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddonError {
    NotFound,
    NotEntitled,
    Other(String),
}

impl From<String> for AddonError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Addon {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub price_cents: i64,
    pub is_free: bool,
    pub is_default_enabled: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Default)]
pub struct BusinessAddon {
    pub addon_id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub price_cents: i64,
    pub is_free: bool,
    pub is_enabled: bool,
    pub enabled_at: Option<NaiveDateTime>,
    pub disabled_at: Option<NaiveDateTime>,
}
