use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::BillingRepository;
use crate::domain::{BillingSummary, Invoice};

#[derive(Clone)]
pub struct SqlxBillingRepository {
    pool: MySqlPool,
}

impl SqlxBillingRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn nullable_limit(value: Option<i64>) -> f64 {
    match value {
        Some(value) if value >= 0 => value as f64,
        _ => 0.0,
    }
}

#[async_trait]
impl BillingRepository for SqlxBillingRepository {
    async fn get_summary(&self, business_id: i64) -> Result<BillingSummary, String> {
        if business_id <= 0 {
            return Err(format!("invalid billing business id {business_id}"));
        }
        let row = sqlx::query(
            "SELECT p.slug, s.status, CAST(s.seat_count AS SIGNED), p.max_seats, s.next_billing_date \
             FROM subscriptions s JOIN plans p ON p.id = s.plan_id \
             WHERE s.business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            let free_row = sqlx::query(
                "SELECT max_seats FROM plans WHERE slug = 'free' AND is_active = TRUE LIMIT 1",
            )
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
            let max_seats = free_row
                .try_get::<Option<i64>, _>(0)
                .map_err(|e| e.to_string())?;
            return Ok(BillingSummary {
                plan: "free".to_string(),
                status: "active".to_string(),
                current_usage: 0.0,
                usage_limit: nullable_limit(max_seats),
                next_billing_date: None,
            });
        };
        let plan: String = row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| {
                "sql: Scan error on column plan: converting NULL to string is unsupported"
                    .to_string()
            })?;
        let status: String = row
            .try_get::<Option<String>, _>(1)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| {
                "sql: Scan error on column status: converting NULL to string is unsupported"
                    .to_string()
            })?;
        let seats: i64 = row
            .try_get::<Option<i64>, _>(2)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| {
                "sql: Scan error on column seat_count: converting NULL to int is unsupported"
                    .to_string()
            })?;
        let max_seats = row
            .try_get::<Option<i64>, _>(3)
            .map_err(|e| e.to_string())?;
        let next_billing_date = row
            .try_get::<Option<NaiveDateTime>, _>(4)
            .map_err(|e| e.to_string())?;
        Ok(BillingSummary {
            plan,
            status,
            current_usage: seats.max(0) as f64,
            usage_limit: nullable_limit(max_seats),
            next_billing_date,
        })
    }

    async fn list_invoices(&self, business_id: i64) -> Result<Vec<Invoice>, String> {
        if business_id <= 0 {
            return Err(format!("invalid billing business id {business_id}"));
        }
        Err("billing invoice history is not available".to_string())
    }
}
