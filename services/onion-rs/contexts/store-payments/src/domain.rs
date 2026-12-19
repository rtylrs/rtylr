use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct PaymentMethod {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub provider: String,
    pub config: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PaymentMethodInput {
    pub provider: String,
    pub config: String,
    pub is_active: bool,
}
