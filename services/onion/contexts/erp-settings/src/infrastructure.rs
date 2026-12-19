use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SettingsRepository;
use crate::domain::{Settings, SettingsInput};

#[derive(Clone)]
pub struct SqlxErpSettingsRepository {
    pool: MySqlPool,
}

impl SqlxErpSettingsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for SqlxErpSettingsRepository {
    async fn get(&self, business_id: i64) -> Result<Option<Settings>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), currency, tax_rate, \
                    low_stock_threshold, CAST(default_warehouse_id AS SIGNED), \
                    CAST(notify_on_low_stock AS SIGNED), CAST(notify_on_expiry AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM erp_business_settings WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(Settings {
            id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
            business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
            currency: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
            tax_rate: row.try_get::<f64, _>(3).map_err(|e| e.to_string())?,
            low_stock_threshold: row.try_get::<f64, _>(4).map_err(|e| e.to_string())?,
            default_warehouse_id: row.try_get::<i64, _>(5).map_err(|e| e.to_string())?,
            notify_on_low_stock: row.try_get::<i64, _>(6).map_err(|e| e.to_string())? != 0,
            notify_on_expiry: row.try_get::<i64, _>(7).map_err(|e| e.to_string())? != 0,
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>(8)
                .map_err(|e| e.to_string())?,
            updated_at: row
                .try_get::<Option<NaiveDateTime>, _>(9)
                .map_err(|e| e.to_string())?,
        }))
    }

    async fn upsert(&self, input: &SettingsInput) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO erp_business_settings \
               (business_id, currency, tax_rate, low_stock_threshold, default_warehouse_id, notify_on_low_stock, notify_on_expiry) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               currency = VALUES(currency), \
               tax_rate = VALUES(tax_rate), \
               low_stock_threshold = VALUES(low_stock_threshold), \
               default_warehouse_id = VALUES(default_warehouse_id), \
               notify_on_low_stock = VALUES(notify_on_low_stock), \
               notify_on_expiry = VALUES(notify_on_expiry), \
               updated_at = CURRENT_TIMESTAMP",
        )
        .bind(input.business_id)
        .bind(&input.currency)
        .bind(input.tax_rate)
        .bind(input.low_stock_threshold)
        .bind(input.default_warehouse_id)
        .bind(input.notify_on_low_stock)
        .bind(input.notify_on_expiry)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
