use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct PriceList {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub currency: String,
    pub is_default: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PriceListInput {
    pub name: String,
    pub currency: String,
    pub is_default: bool,
}
