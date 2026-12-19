use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::AddonRepository;
use crate::domain::{Addon, AddonError, BusinessAddon};

#[derive(Clone)]
pub struct SqlxAddonRepository {
    pool: MySqlPool,
}

impl SqlxAddonRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_decimal(raw: Option<String>) -> i64 {
    raw.and_then(|value| onion_platform::money::from_string(&value))
        .unwrap_or(0)
}

#[async_trait]
impl AddonRepository for SqlxAddonRepository {
    async fn list_all(&self) -> Result<Vec<Addon>, AddonError> {
        let rows = sqlx::query(
            "SELECT id, name, description, icon, CAST(price AS CHAR), \
                    CAST(is_free AS SIGNED), CAST(is_default_enabled AS SIGNED), \
                    CAST(sort_order AS SIGNED) \
             FROM addons ORDER BY sort_order ASC LIMIT 100",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| AddonError::Other(error.to_string()))?;
        let mut addons = Vec::with_capacity(rows.len());
        for row in rows {
            addons.push(Addon {
                id: row
                    .try_get::<String, _>(0)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(1)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                description: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .unwrap_or_default(),
                icon: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .unwrap_or_default(),
                price_cents: parse_decimal(
                    row.try_get::<Option<String>, _>(4)
                        .map_err(|e| AddonError::Other(e.to_string()))?,
                ),
                is_free: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                is_default_enabled: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                sort_order: row
                    .try_get::<Option<i64>, _>(7)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .unwrap_or(0),
            });
        }
        Ok(addons)
    }

    async fn list_for_business(&self, business_id: i64) -> Result<Vec<BusinessAddon>, AddonError> {
        let rows = sqlx::query(
            "SELECT ba.addon_id, CAST(ba.is_enabled AS SIGNED), CAST(ba.enabled_at AS DATETIME) AS enabled_at, CAST(ba.disabled_at AS DATETIME) AS disabled_at, \
                    a.name, a.description, a.icon, CAST(a.price AS CHAR), \
                    CAST(a.is_free AS SIGNED) \
             FROM business_addons ba \
             JOIN addons a ON a.id = ba.addon_id \
             WHERE ba.business_id = ? LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| AddonError::Other(error.to_string()))?;
        let mut addons = Vec::with_capacity(rows.len());
        for row in rows {
            addons.push(BusinessAddon {
                addon_id: row
                    .try_get::<String, _>(0)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                is_enabled: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                enabled_at: row
                    .try_get::<Option<NaiveDateTime>, _>(2)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                disabled_at: row
                    .try_get::<Option<NaiveDateTime>, _>(3)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(4)
                    .map_err(|e| AddonError::Other(e.to_string()))?,
                description: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .unwrap_or_default(),
                icon: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .unwrap_or_default(),
                price_cents: parse_decimal(
                    row.try_get::<Option<String>, _>(7)
                        .map_err(|e| AddonError::Other(e.to_string()))?,
                ),
                is_free: row
                    .try_get::<Option<i64>, _>(8)
                    .map_err(|e| AddonError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
            });
        }
        Ok(addons)
    }

    async fn has_active_grant(&self, business_id: i64, addon_id: &str) -> Result<bool, AddonError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM manual_addon_grants \
             WHERE business_id = ? AND addon_id = ? AND revoked_at IS NULL \
               AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)",
        )
        .bind(business_id)
        .bind(addon_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| AddonError::Other(error.to_string()))?;
        let count = row
            .try_get::<i64, _>(0)
            .map_err(|e| AddonError::Other(e.to_string()))?;
        Ok(count > 0)
    }

    async fn enable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError> {
        sqlx::query(
            "INSERT INTO business_addons (business_id, addon_id, is_enabled, enabled_at) \
             VALUES (?, ?, true, NOW()) \
             ON DUPLICATE KEY UPDATE is_enabled = true, enabled_at = NOW(), disabled_at = NULL",
        )
        .bind(business_id)
        .bind(addon_id)
        .execute(&self.pool)
        .await
        .map_err(|error| AddonError::Other(error.to_string()))?;
        Ok(())
    }

    async fn disable(&self, business_id: i64, addon_id: &str) -> Result<(), AddonError> {
        sqlx::query(
            "UPDATE business_addons SET is_enabled = false, disabled_at = NOW() \
             WHERE business_id = ? AND addon_id = ?",
        )
        .bind(business_id)
        .bind(addon_id)
        .execute(&self.pool)
        .await
        .map_err(|error| AddonError::Other(error.to_string()))?;
        Ok(())
    }
}
