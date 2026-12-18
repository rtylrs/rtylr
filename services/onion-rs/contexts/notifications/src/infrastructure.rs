use crate::{
    application::{ProfileStore, UnsubscribeLinks},
    domain::ProfileError,
};
use chrono::{DateTime, Utc};
use sqlx::MySqlPool;

pub struct SqlxProfiles(pub MySqlPool);

#[async_trait::async_trait]
impl ProfileStore for SqlxProfiles {
    async fn language(&self, user: i64) -> Result<Option<String>, ProfileError> {
        sqlx::query_scalar("SELECT language FROM hub_notification_profiles WHERE user_id = ?")
            .bind(user)
            .fetch_optional(&self.0)
            .await
            .map_err(|_| ProfileError::Storage)
    }
    async fn save(&self, user: i64, language: &str) -> Result<(), ProfileError> {
        sqlx::query("INSERT INTO hub_notification_profiles (user_id, language) VALUES (?, ?) ON DUPLICATE KEY UPDATE language = VALUES(language)")
            .bind(user).bind(language).execute(&self.0).await.map_err(|_|ProfileError::Storage)?;
        Ok(())
    }
}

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
