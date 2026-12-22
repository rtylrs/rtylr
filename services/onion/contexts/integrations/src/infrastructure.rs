use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::IntegrationRepository;
use crate::domain::{Integration, IntegrationError};

#[derive(Clone)]
pub struct SqlxIntegrationRepository {
    pool: MySqlPool,
}

impl SqlxIntegrationRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl IntegrationRepository for SqlxIntegrationRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Integration>, IntegrationError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    provider, status, CAST(config AS CHAR), CAST(connected_at AS DATETIME) AS connected_at, CAST(created_at AS DATETIME) AS created_at \
             FROM hub_integrations WHERE business_id = ? \
             ORDER BY hub_integrations.created_at DESC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| IntegrationError::Other(error.to_string()))?;
        let mut integrations = Vec::with_capacity(rows.len());
        for row in rows {
            let config = row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| IntegrationError::Other(e.to_string()))?
                .map(|value| value.into_bytes())
                .unwrap_or_default();
            integrations.push(Integration {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                provider: row
                    .try_get::<String, _>(3)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                status: row
                    .try_get::<String, _>(4)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                config,
                connected_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| IntegrationError::Other(e.to_string()))?,
            });
        }
        Ok(integrations)
    }

    async fn connect(
        &self,
        business_id: i64,
        provider: &str,
        config: &[u8],
    ) -> Result<i64, IntegrationError> {
        let config = std::str::from_utf8(config)
            .map_err(|error| IntegrationError::Other(error.to_string()))?;
        let existing =
            sqlx::query("SELECT id FROM hub_integrations WHERE business_id = ? AND provider = ? ORDER BY id LIMIT 1")
                .bind(business_id)
                .bind(provider)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| IntegrationError::Other(error.to_string()))?;
        if let Some(row) = existing {
            let id = row
                .try_get::<i64, _>(0)
                .map_err(|e| IntegrationError::Other(e.to_string()))?;
            sqlx::query(
                "UPDATE hub_integrations SET status = 'connected', config = ?, connected_at = NOW() \
                 WHERE id = ? AND business_id = ?",
            )
            .bind(config)
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| IntegrationError::Other(error.to_string()))?;
            return Ok(id);
        }
        let result = sqlx::query(
            "INSERT INTO hub_integrations (owner_id, business_id, provider, status, config, connected_at) \
             VALUES (?, ?, ?, 'connected', ?, NOW())",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(provider)
        .bind(config)
        .execute(&self.pool)
        .await
        .map_err(|error| IntegrationError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn disconnect(
        &self,
        business_id: i64,
        integration_id: i64,
    ) -> Result<(), IntegrationError> {
        let result = sqlx::query("DELETE FROM hub_integrations WHERE id = ? AND business_id = ?")
            .bind(integration_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| IntegrationError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(IntegrationError::NotFound);
        }
        Ok(())
    }
}
