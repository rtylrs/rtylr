use crate::application::UnsubscribeLinks;
use chrono::{DateTime, Utc};
use sqlx::MySqlPool;

pub struct SqlxUnsubscribeLinks(pub MySqlPool);

#[async_trait::async_trait]
impl UnsubscribeLinks for SqlxUnsubscribeLinks {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String> {
        sqlx::query(
            "DELETE FROM hub_notification_unsubscribe_tokens WHERE created_at < ? LIMIT 5000",
        )
        .bind(cutoff.naive_utc())
        .execute(&self.0)
        .await
        .map_err(|err| err.to_string())?;
        Ok(())
    }
}
