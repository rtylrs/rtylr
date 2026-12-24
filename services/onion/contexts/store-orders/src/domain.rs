use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct StoreOrder {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub customer_email: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub status: String,
    pub subtotal: f64,
    pub tax: f64,
    pub shipping_cost: f64,
    pub total: f64,
    pub shipping_address: String,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreOrderItem {
    pub id: i64,
    pub order_id: i64,
    pub product_id: i64,
    pub name: String,
    pub quantity: i64,
    pub price: f64,
    pub total: f64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreOrderDetail {
    pub order: StoreOrder,
    pub items: Vec<StoreOrderItem>,
}

#[derive(Debug, Clone, Default)]
pub struct StoreOrderPage {
    pub orders: Vec<StoreOrder>,
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct StoreOrderItemInput {
    pub product_id: i64,
    pub name: String,
    pub quantity: i64,
    pub price: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Default)]
pub struct StoreOrderInput {
    pub customer_email: String,
    pub customer_name: String,
    pub customer_phone: String,
    pub status: String,
    pub subtotal: f64,
    pub tax: f64,
    pub shipping_cost: f64,
    pub total: f64,
    pub shipping_address: String,
    pub notes: String,
    pub items: Vec<StoreOrderItemInput>,
    pub marketing_opt_in: bool,
}

pub const INVALID_AMOUNT_MESSAGE: &str = "invalid amount: monetary values cannot be negative";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreOrderError {
    Missing,
    InvalidStatus,
    InsufficientStock,
    InvalidAmount,
    Other(String),
}

impl StoreOrderError {
    pub fn other(error: impl ToString) -> Self {
        Self::Other(error.to_string())
    }
}
