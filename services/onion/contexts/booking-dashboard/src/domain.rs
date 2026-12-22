#[derive(Debug, Clone, Default)]
pub struct DashboardData {
    pub today_count: i64,
    pub upcoming_count: i64,
    pub cancellation_rate: f64,
    pub revenue: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DashboardTotals {
    pub today: i64,
    pub upcoming: i64,
    pub month: i64,
    pub month_cancelled: i64,
    pub month_revenue: f64,
}
