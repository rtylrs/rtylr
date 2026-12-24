use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SettingsRepository;
use crate::domain::{Settings, SettingsInput};

#[derive(Clone)]
pub struct SqlxCrmSettingsRepository {
    pool: MySqlPool,
}

impl SqlxCrmSettingsRepository {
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
impl SettingsRepository for SqlxCrmSettingsRepository {
    async fn get(&self, business_id: i64) -> Result<Settings, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(COALESCE(default_consent, 1) AS SIGNED), \
                    from_email, from_name, sms_sender_id, timezone, \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM crm_settings WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(Settings {
                owner_id: business_id,
                business_id,
                default_consent: true,
                ..Default::default()
            });
        };
        let settings = Settings {
            id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
            owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
            business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
            default_consent: row.try_get::<i64, _>(3).map_err(|e| e.to_string())? != 0,
            from_email: row
                .try_get::<Option<String>, _>(4)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            from_name: row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            sms_sender_id: row
                .try_get::<Option<String>, _>(6)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            timezone: row
                .try_get::<Option<String>, _>(7)
                .map_err(|e| e.to_string())?
                .unwrap_or_default(),
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>(8)
                .map_err(|e| e.to_string())?,
            updated_at: row
                .try_get::<Option<NaiveDateTime>, _>(9)
                .map_err(|e| e.to_string())?,
        };
        Ok(settings)
    }

    async fn upsert(&self, input: &SettingsInput) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO crm_settings \
               (owner_id, business_id, default_consent, from_email, from_name, sms_sender_id, timezone) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               default_consent = VALUES(default_consent), \
               from_email = VALUES(from_email), \
               from_name = VALUES(from_name), \
               sms_sender_id = VALUES(sms_sender_id), \
               timezone = VALUES(timezone)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(input.default_consent)
        .bind(optional(&input.from_email))
        .bind(optional(&input.from_name))
        .bind(optional(&input.sms_sender_id))
        .bind(optional(&input.timezone))
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn business_timezone(&self, business_id: i64) -> Result<String, String> {
        let zone =
            sqlx::query_scalar::<_, Option<String>>("SELECT timezone FROM businesses WHERE id = ?")
                .bind(business_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| error.to_string())?
                .flatten()
                .unwrap_or_default();
        Ok(zone)
    }
}
