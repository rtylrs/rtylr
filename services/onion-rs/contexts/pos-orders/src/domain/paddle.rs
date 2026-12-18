#[derive(Debug, Clone, Default)]
pub struct PaddleOrder {
    pub payment_status: String,
    pub total: f64,
    pub order_number: String,
}

#[derive(Debug, Clone, Default)]
pub struct PaddlePaymentResult {
    pub transaction_id: String,
    pub checkout_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaddlePaymentError {
    Missing,
    AlreadyPaid,
    NonPositiveTotal,
    Provider(String),
    Storage(String),
}
