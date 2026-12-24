use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::developer::domain::{
    ApiKeyRecord, DeveloperError, WebhookDeliveryRecord, WebhookRecord,
};

fn parse_string_array(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default()
}

fn map_api_key(row: &sqlx::mysql::MySqlRow) -> ApiKeyRecord {
    ApiKeyRecord {
        id: row.get(0),
        name: row.get(1),
        key_prefix: row.get(2),
        scopes: parse_string_array(row.get(3)),
        last_used_at: row.get(4),
        expires_at: row.get(5),
        is_active: row.get::<Option<i64>, _>(6).unwrap_or(0) != 0,
        created_at: row.get(7),
    }
}

fn map_webhook(row: &sqlx::mysql::MySqlRow) -> WebhookRecord {
    WebhookRecord {
        id: row.get(0),
        url: row.get(1),
        events: parse_string_array(row.get(2)),
        is_active: row.get::<Option<i64>, _>(3).unwrap_or(0) != 0,
        created_at: row.get(4),
        last_triggered_at: row.get(5),
    }
}

#[derive(Clone)]
pub struct DeveloperRepository {
    pub pool: MySqlPool,
}

impl DeveloperRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn list_api_keys(&self, business_id: i64) -> Result<Vec<ApiKeyRecord>, String> {
        let rows = sqlx::query(
            "SELECT id, name, key_prefix, CAST(scopes AS CHAR), CAST(last_used_at AS DATETIME) AS last_used_at, CAST(expires_at AS DATETIME) AS expires_at, \
                    CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM hub_api_keys WHERE business_id = ? AND is_active = TRUE \
             ORDER BY hub_api_keys.created_at DESC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows.iter().map(map_api_key).collect())
    }

    pub async fn create_api_key(
        &self,
        owner_id: i64,
        business_id: i64,
        name: &str,
        key_hash: &str,
        key_prefix: &str,
        scopes: &[String],
    ) -> Result<i64, String> {
        let scopes_json = serde_json::to_string(scopes).map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO hub_api_keys (owner_id, business_id, name, key_hash, key_prefix, scopes) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(name)
        .bind(key_hash)
        .bind(key_prefix)
        .bind(scopes_json)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    pub async fn revoke_api_key(
        &self,
        business_id: i64,
        key_id: i64,
    ) -> Result<(), DeveloperError> {
        let exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hub_api_keys WHERE id = ? AND business_id = ?",
        )
        .bind(key_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| DeveloperError::Other(error.to_string()))?;
        if exists == 0 {
            return Err(DeveloperError::ApiKeyNotFound);
        }
        sqlx::query("UPDATE hub_api_keys SET is_active = FALSE WHERE id = ? AND business_id = ?")
            .bind(key_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| DeveloperError::Other(error.to_string()))?;
        Ok(())
    }

    pub async fn list_webhooks(&self, business_id: i64) -> Result<Vec<WebhookRecord>, String> {
        let rows = sqlx::query(
            "SELECT id, url, CAST(events AS CHAR), CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at, \
                    CAST(last_triggered_at AS DATETIME) AS last_triggered_at \
             FROM hub_webhooks WHERE business_id = ? \
             ORDER BY hub_webhooks.created_at DESC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(rows.iter().map(map_webhook).collect())
    }

    pub async fn create_webhook(
        &self,
        owner_id: i64,
        business_id: i64,
        url: &str,
        events: &[String],
        secret: &str,
    ) -> Result<i64, String> {
        let events_json = serde_json::to_string(events).map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO hub_webhooks (owner_id, business_id, url, events, secret) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(url)
        .bind(events_json)
        .bind(secret)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn webhook_exists(&self, business_id: i64, webhook_id: i64) -> bool {
        sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS(SELECT 1 FROM hub_webhooks WHERE id = ? AND business_id = ?)",
        )
        .bind(webhook_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map(|value| value != 0)
        .unwrap_or(false)
    }

    pub async fn get_webhook(
        &self,
        business_id: i64,
        webhook_id: i64,
    ) -> Result<Option<WebhookRecord>, DeveloperError> {
        let row = sqlx::query(
            "SELECT id, url, CAST(events AS CHAR), CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at, \
                    CAST(last_triggered_at AS DATETIME) AS last_triggered_at \
             FROM hub_webhooks WHERE id = ? AND business_id = ?",
        )
        .bind(webhook_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| DeveloperError::Other(error.to_string()))?;
        Ok(row.as_ref().map(map_webhook))
    }

    pub async fn update_webhook(
        &self,
        business_id: i64,
        webhook_id: i64,
        url: &str,
        events: &[String],
        is_active: bool,
    ) -> Result<(), DeveloperError> {
        if !self.webhook_exists(business_id, webhook_id).await {
            return Err(DeveloperError::WebhookNotFound);
        }
        let events_json = serde_json::to_string(events)
            .map_err(|error| DeveloperError::Other(error.to_string()))?;
        sqlx::query(
            "UPDATE hub_webhooks SET url = ?, events = ?, is_active = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(url)
        .bind(events_json)
        .bind(is_active)
        .bind(webhook_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| DeveloperError::Other(error.to_string()))?;
        Ok(())
    }

    pub async fn delete_webhook(
        &self,
        business_id: i64,
        webhook_id: i64,
    ) -> Result<(), DeveloperError> {
        if !self.webhook_exists(business_id, webhook_id).await {
            return Err(DeveloperError::WebhookNotFound);
        }
        sqlx::query("DELETE FROM hub_webhooks WHERE id = ? AND business_id = ?")
            .bind(webhook_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| DeveloperError::Other(error.to_string()))?;
        Ok(())
    }

    pub async fn rotate_webhook_secret(
        &self,
        business_id: i64,
        webhook_id: i64,
        secret: &str,
    ) -> Result<(), DeveloperError> {
        let result =
            sqlx::query("UPDATE hub_webhooks SET secret = ? WHERE id = ? AND business_id = ?")
                .bind(secret)
                .bind(webhook_id)
                .bind(business_id)
                .execute(&self.pool)
                .await
                .map_err(|error| DeveloperError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(DeveloperError::WebhookNotFound);
        }
        Ok(())
    }

    pub async fn list_deliveries(
        &self,
        business_id: i64,
        webhook_id: i64,
        status: &str,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WebhookDeliveryRecord>, i64), String> {
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM webhook_deliveries d \
             WHERE d.business_id = ? \
               AND (? = 0 OR d.webhook_id = ?) \
               AND (? = '' OR d.status = ?)",
        )
        .bind(business_id)
        .bind(webhook_id)
        .bind(webhook_id)
        .bind(status)
        .bind(status)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let rows = sqlx::query(
            "SELECT CAST(d.id AS SIGNED), d.webhook_id, CAST(d.event_id AS SIGNED), d.status, \
                    CAST(d.attempts AS SIGNED), CAST(d.max_attempts AS SIGNED), \
                    CAST(d.response_status AS SIGNED), d.last_error, CAST(d.next_attempt_at AS DATETIME) AS next_attempt_at, \
                    CAST(d.delivered_at AS DATETIME) AS delivered_at, CAST(d.created_at AS DATETIME) AS created_at, \
                    COALESCE(e.event_type, '') \
             FROM webhook_deliveries d \
             LEFT JOIN platform_events e ON e.id = d.event_id AND e.business_id = d.business_id \
             WHERE d.business_id = ? \
               AND (? = 0 OR d.webhook_id = ?) \
               AND (? = '' OR d.status = ?) \
             ORDER BY d.id DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(webhook_id)
        .bind(webhook_id)
        .bind(status)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(WebhookDeliveryRecord {
                id: row.get(0),
                webhook_id: row.get(1),
                event_id: row.get(2),
                event_type: row.get(11),
                status: row.get(3),
                attempts: row.get::<Option<i64>, _>(4).unwrap_or(0) as i32,
                max_attempts: row.get::<Option<i64>, _>(5).unwrap_or(0) as i32,
                response_status: row.get::<Option<i64>, _>(6).unwrap_or(0) as i32,
                last_error: row.get::<Option<String>, _>(7).unwrap_or_default(),
                next_attempt_at: row.get(8),
                delivered_at: row.get(9),
                created_at: row.get(10),
            });
        }
        Ok((records, total))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn deliveries_show_event_types_of_their_own_business() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL"))
            .await?;
        sqlx::raw_sql(
            "CREATE TEMPORARY TABLE deliveries_fixture LIKE webhook_deliveries;
             ALTER TABLE deliveries_fixture RENAME TO webhook_deliveries;
             INSERT INTO webhook_deliveries (id, business_id, webhook_id, event_id, status) VALUES
               (1, 10, 5, 100, 'dead'), (2, 10, 5, 200, 'dead'), (3, 10, 6, 0, 'pending'), (4, 20, 7, 200, 'dead');
             CREATE TEMPORARY TABLE events_fixture LIKE platform_events;
             ALTER TABLE events_fixture RENAME TO platform_events;
             INSERT INTO platform_events
               (id, business_id, event_type, subject_type, subject_id, payload, dedupe_key) VALUES
               (100, 10, 'order_created', 'order', 1, '{}', 'a'), (200, 20, 'order_paid', 'order', 2, '{}', 'b');",
        )
        .execute(&pool)
        .await?;
        let repository = DeveloperRepository::new(pool);
        let list = |webhook_id, status, limit| {
            let repository = &repository;
            async move {
                let (rows, total) = repository
                    .list_deliveries(10, webhook_id, status, limit, 0)
                    .await
                    .unwrap();
                let rows: Vec<_> = rows
                    .into_iter()
                    .map(|row| (row.id, row.event_id, row.event_type))
                    .collect();
                (rows, total)
            }
        };
        let row = |id, event_id, event_type: &str| (id, event_id, event_type.to_string());
        assert_eq!(
            list(0, "", 50).await,
            (
                vec![row(3, 0, ""), row(2, 200, ""), row(1, 100, "order_created")],
                3
            )
        );
        assert_eq!(list(5, "dead", 1).await, (vec![row(2, 200, "")], 2));
        Ok(())
    }
}
