use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::PaymentMethodRepository;
use crate::domain::{PaymentMethod, PaymentMethodInput};

#[derive(Clone)]
pub struct SqlxPaymentMethodRepository {
    pool: MySqlPool,
}

impl SqlxPaymentMethodRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[async_trait]
impl PaymentMethodRepository for SqlxPaymentMethodRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<PaymentMethod>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    provider, COALESCE(CAST(config AS CHAR), '{}'), CAST(is_active AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM store_payment_methods WHERE business_id = ? \
             ORDER BY provider ASC, id ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(PaymentMethod {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                provider: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                config: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_else(|| "{}".to_string()),
                is_active: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &PaymentMethodInput,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO store_payment_methods \
               (owner_id, business_id, provider, config, is_active) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.provider)
        .bind(optional(&input.config))
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &PaymentMethodInput,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE store_payment_methods SET provider = ?, config = ?, is_active = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.provider)
        .bind(optional(&input.config))
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
