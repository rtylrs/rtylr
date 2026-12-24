use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct DaySummary {
    pub total_sales: f64,
    pub total_tax: f64,
    pub total_tips: f64,
    pub total_refunds: f64,
    pub total_orders: i32,
    pub payment_breakdown: HashMap<String, f64>,
}
