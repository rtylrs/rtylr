#[derive(Debug, Clone, Default)]
pub struct CheckoutCreateInput {
    pub session_id: String,
    pub customer_email: String,
    pub items: String,
    pub subtotal: f64,
    pub tax: f64,
    pub total: f64,
    pub marketing_opt_in: bool,
}
