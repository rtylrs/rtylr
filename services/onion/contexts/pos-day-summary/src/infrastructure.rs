use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{NaiveDate, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::DaySummaryRepository;
use crate::domain::DaySummary;

#[derive(Clone)]
pub struct SqlxDaySummaryRepository {
    pool: MySqlPool,
}

impl SqlxDaySummaryRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_float(raw: Option<String>) -> f64 {
    raw.and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

#[async_trait]
impl DaySummaryRepository for SqlxDaySummaryRepository {
    async fn get_day_summary(&self, business_id: i64, date: &str) -> Result<DaySummary, String> {
        let date = if date.is_empty() {
            Utc::now().date_naive().format("%Y-%m-%d").to_string()
        } else {
            date.to_string()
        };
        let day =
            NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|error| error.to_string())?;
        let start = day
            .and_hms_opt(0, 0, 0)
            .ok_or_else(|| "invalid date".to_string())?;
        let end = start + chrono::Duration::days(1);
        let totals = sqlx::query(
            "SELECT CAST(COALESCE(SUM(total), 0) AS CHAR), \
                    CAST(COALESCE(SUM(tax_amount), 0) AS CHAR), \
                    CAST(COALESCE(SUM(tip_amount), 0) AS CHAR), \
                    COUNT(*) \
             FROM pos_orders \
             WHERE business_id = ? AND payment_status = 'paid' \
               AND paid_at >= ? AND paid_at < ?",
        )
        .bind(business_id)
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool);
        let refunds = sqlx::query(
            "SELECT CAST(COALESCE(SUM(r.amount), 0) AS CHAR) FROM pos_refunds r \
             JOIN pos_orders o ON o.id = r.order_id AND o.business_id = r.business_id \
             WHERE r.business_id = ? \
               AND r.refunded_at >= ? AND r.refunded_at < ?",
        )
        .bind(business_id)
        .bind(start)
        .bind(end)
        .fetch_one(&self.pool);
        let breakdown = sqlx::query(
            "SELECT COALESCE(p.method,o.payment_method), CAST(COALESCE(SUM(COALESCE(p.amount,o.total)), 0) AS CHAR)
             FROM pos_orders o
             LEFT JOIN pos_order_payments p ON p.order_id=o.id AND EXISTS (
                 SELECT 1 FROM pos_audit_log a WHERE a.business_id=o.business_id
                   AND a.entity_id=o.id AND a.entity_type='order' AND a.action='gift_card.settled'
             )
             WHERE o.business_id = ? AND o.payment_status = 'paid'
               AND o.paid_at >= ? AND o.paid_at < ?
             GROUP BY COALESCE(p.method,o.payment_method) LIMIT 200",
        )
        .bind(business_id)
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool);
        let (row, refund_row, breakdown_rows) =
            tokio::try_join!(totals, refunds, breakdown).map_err(|error| error.to_string())?;
        let mut summary = DaySummary {
            total_sales: parse_float(
                row.try_get::<Option<String>, _>(0)
                    .map_err(|e| e.to_string())?,
            ),
            total_tax: parse_float(
                row.try_get::<Option<String>, _>(1)
                    .map_err(|e| e.to_string())?,
            ),
            total_tips: parse_float(
                row.try_get::<Option<String>, _>(2)
                    .map_err(|e| e.to_string())?,
            ),
            total_orders: row.try_get::<i64, _>(3).map_err(|e| e.to_string())? as i32,
            total_refunds: 0.0,
            payment_breakdown: HashMap::new(),
        };
        summary.total_refunds = parse_float(
            refund_row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| e.to_string())?,
        );
        let mut breakdown = HashMap::with_capacity(breakdown_rows.len());
        for row in breakdown_rows {
            let method = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            let total = parse_float(
                row.try_get::<Option<String>, _>(1)
                    .map_err(|e| e.to_string())?,
            );
            breakdown.insert(method, total);
        }
        summary.payment_breakdown = breakdown;
        Ok(summary)
    }
}
