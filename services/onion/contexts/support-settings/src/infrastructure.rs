use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SettingsRepository;
use crate::domain::{Settings, SettingsInput, DEFAULT_SLA_HOURS};

#[derive(Clone)]
pub struct SqlxSupportSettingsRepository {
    pool: MySqlPool,
}

impl SqlxSupportSettingsRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SettingsRepository for SqlxSupportSettingsRepository {
    async fn get(&self, business_id: i64) -> Result<Settings, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(COALESCE(auto_assign, 0) AS SIGNED), \
                    CAST(COALESCE(sla_hours, 24) AS SIGNED), \
                    CAST(COALESCE(business_hours, JSON_OBJECT()) AS CHAR), \
                    notification_email, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM support_settings WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(Settings {
                business_id,
                sla_hours: DEFAULT_SLA_HOURS,
                ..Default::default()
            });
        };
        Ok(Settings {
            id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
            business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
            auto_assign: row.try_get::<i64, _>(2).map_err(|e| e.to_string())? != 0,
            sla_hours: row.try_get::<i64, _>(3).map_err(|e| e.to_string())? as i32,
            business_hours: row
                .try_get::<Option<String>, _>(4)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            notification_email: row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>(6)
                .map_err(|e| e.to_string())?,
            updated_at: row
                .try_get::<Option<NaiveDateTime>, _>(7)
                .map_err(|e| e.to_string())?,
        })
    }

    async fn upsert(&self, input: &SettingsInput) -> Result<(), String> {
        let business_hours = if input.business_hours.is_empty() {
            "{}".to_string()
        } else {
            input.business_hours.clone()
        };
        sqlx::query(
            "INSERT INTO support_settings (business_id, auto_assign, sla_hours, business_hours, notification_email) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE auto_assign = VALUES(auto_assign), sla_hours = VALUES(sla_hours), \
             business_hours = VALUES(business_hours), notification_email = VALUES(notification_email)",
        )
        .bind(input.business_id)
        .bind(input.auto_assign)
        .bind(input.sla_hours)
        .bind(business_hours)
        .bind(if input.notification_email.is_empty() {
            None
        } else {
            Some(input.notification_email.as_str())
        })
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
