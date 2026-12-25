use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::KpiRepository;
use crate::domain::KpiSummary;

#[derive(Clone)]
pub struct SqlxKpiRepository {
    pool: MySqlPool,
}

impl SqlxKpiRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

async fn count(pool: &MySqlPool, sql: &'static str, business_id: i64) -> Result<i64, String> {
    sqlx::query_scalar::<_, i64>(sql)
        .bind(business_id)
        .fetch_one(pool)
        .await
        .map_err(|error| error.to_string())
}

#[async_trait]
impl KpiRepository for SqlxKpiRepository {
    async fn get_kpis(&self, business_id: i64) -> Result<KpiSummary, String> {
        let staff_count = count(
            &self.pool,
            "SELECT COUNT(*) FROM hr_staff WHERE business_id = ? AND status = 'active'",
            business_id,
        )
        .await?;
        let customer_count = count(
            &self.pool,
            "SELECT COUNT(*) FROM crm_customers WHERE business_id = ?",
            business_id,
        )
        .await?;
        let low_stock_count = count(
            &self.pool,
            "SELECT COUNT(*) FROM erp_products \
             WHERE business_id = ? AND is_active = TRUE AND track_inventory = TRUE \
               AND low_stock_threshold IS NOT NULL \
               AND stock_quantity <= low_stock_threshold",
            business_id,
        )
        .await?;
        let (order_count, revenue) = sqlx::query_as::<_, (i64, f64)>(
            "SELECT COUNT(*), CAST(COALESCE(SUM(total), 0) AS DOUBLE) \
             FROM pos_orders \
             WHERE business_id = ? \
               AND created_at >= CURDATE() \
               AND created_at < CURDATE() + INTERVAL 1 DAY",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(KpiSummary {
            revenue,
            order_count,
            staff_count,
            customer_count,
            low_stock_count,
            active_apps: 0,
        })
    }
}
