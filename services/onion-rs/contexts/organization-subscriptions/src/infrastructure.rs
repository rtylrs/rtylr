use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Connection;

use crate::application::SubscriptionRepository;

#[derive(Clone)]
pub struct SqlxSubscriptionRepository {
    pool: MySqlPool,
}

impl SqlxSubscriptionRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SubscriptionRepository for SqlxSubscriptionRepository {
    async fn apply_paddle_subscription_event(
        &self,
        event_id: &str,
        paddle_subscription_id: &str,
        occurred_at: DateTime<Utc>,
        fallback_business_id: i64,
        paddle_customer_id: &str,
        status: &str,
    ) -> Result<(bool, i64), String> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| error.to_string())?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut *conn)
            .await
            .map_err(|error| error.to_string())?;
        let mut tx = conn.begin().await.map_err(|error| error.to_string())?;

        let last: Option<NaiveDateTime> = sqlx::query_scalar::<_, NaiveDateTime>(
            "SELECT occurred_at FROM paddle_webhook_events \
             WHERE paddle_subscription_id = ? ORDER BY occurred_at DESC LIMIT 1 FOR UPDATE",
        )
        .bind(paddle_subscription_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let occurred_naive = occurred_at.naive_utc();
        if let Some(last) = last {
            if occurred_naive < last {
                sqlx::query(
                    "INSERT IGNORE INTO paddle_webhook_events \
                       (event_id, paddle_subscription_id, occurred_at) VALUES (?, ?, ?)",
                )
                .bind(event_id)
                .bind(paddle_subscription_id)
                .bind(occurred_naive)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                tx.commit().await.map_err(|error| error.to_string())?;
                return Ok((false, 0));
            }
        }

        let inserted = sqlx::query(
            "INSERT IGNORE INTO paddle_webhook_events \
               (event_id, paddle_subscription_id, occurred_at) VALUES (?, ?, ?)",
        )
        .bind(event_id)
        .bind(paddle_subscription_id)
        .bind(occurred_naive)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        if inserted.rows_affected() == 0 {
            tx.commit().await.map_err(|error| error.to_string())?;
            return Ok((false, 0));
        }

        let found_business_id: Option<i64> = sqlx::query_scalar(
            "SELECT CAST(business_id AS SIGNED) FROM subscriptions \
             WHERE paddle_subscription_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(paddle_subscription_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let business_id = found_business_id.unwrap_or(fallback_business_id);
        if business_id == 0 {
            return Err(format!(
                "cannot resolve business from paddle subscription {paddle_subscription_id}"
            ));
        }

        let result = sqlx::query(
            "UPDATE subscriptions SET paddle_subscription_id = ?, paddle_customer_id = ?, \
                    status = ?, updated_at = CURRENT_TIMESTAMP WHERE business_id = ?",
        )
        .bind(paddle_subscription_id)
        .bind(if paddle_customer_id.is_empty() {
            None
        } else {
            Some(paddle_customer_id)
        })
        .bind(if status.is_empty() {
            None
        } else {
            Some(status)
        })
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        if result.rows_affected() == 0 {
            return Err(format!(
                "no subscription row for business {business_id} yet; retry after local creation"
            ));
        }
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok((true, business_id))
    }
}
