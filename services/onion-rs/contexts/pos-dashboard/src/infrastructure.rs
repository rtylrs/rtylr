use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::DashboardRepository;
use crate::domain::DashboardStats;

#[derive(Clone)]
pub struct SqlxDashboardRepository {
    pool: MySqlPool,
}

impl SqlxDashboardRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_float(value: Option<String>) -> f64 {
    value.and_then(|raw| raw.parse::<f64>().ok()).unwrap_or(0.0)
}

#[async_trait]
impl DashboardRepository for SqlxDashboardRepository {
    async fn get_dashboard_stats(&self, business_id: i64) -> Result<DashboardStats, String> {
        let sales = sqlx::query(
            "SELECT CAST(COALESCE(SUM(total), 0) AS CHAR), COUNT(*), \
                    CAST(COALESCE(AVG(total), 0) AS CHAR) \
             FROM pos_orders \
             WHERE business_id = ? AND payment_status = 'paid' \
               AND paid_at >= CURDATE() \
               AND paid_at < DATE_ADD(CURDATE(), INTERVAL 1 DAY)",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut stats = DashboardStats {
            total_sales: parse_float(
                sales
                    .try_get::<Option<String>, _>(0)
                    .map_err(|e| e.to_string())?,
            ),
            order_count: sales.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
            avg_order: parse_float(
                sales
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| e.to_string())?,
            ),
            table_turnover: 0.0,
        };
        let turnover = sqlx::query(
            "SELECT COUNT(*), \
                    CAST(COALESCE(SUM(CASE WHEN status != 'available' THEN 1 ELSE 0 END), 0) AS CHAR) \
             FROM pos_tables WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let table_count: i64 = turnover.try_get(0).map_err(|e| e.to_string())?;
        if table_count > 0 {
            stats.table_turnover = parse_float(
                turnover
                    .try_get::<Option<String>, _>(1)
                    .map_err(|e| e.to_string())?,
            ) / table_count as f64;
        }
        Ok(stats)
    }
}
