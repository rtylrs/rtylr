use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct ShippingMethod {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub price: f64,
    pub estimated_days: i32,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ShippingMethodInput {
    pub name: String,
    pub price: f64,
    pub estimated_days: i32,
    pub is_active: bool,
}
