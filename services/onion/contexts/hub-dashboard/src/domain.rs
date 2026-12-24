#[derive(Debug, Clone, Default)]
pub struct KpiSummary {
    pub revenue: f64,
    pub order_count: i64,
    pub staff_count: i64,
    pub customer_count: i64,
    pub low_stock_count: i64,
    pub active_apps: i64,
}
