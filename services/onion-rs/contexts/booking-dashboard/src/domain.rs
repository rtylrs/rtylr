#[derive(Debug, Clone, Default)]
pub struct DashboardData {
    pub today_count: i64,
    pub upcoming_count: i64,
    pub cancellation_rate: f64,
    pub revenue: f64,
}
