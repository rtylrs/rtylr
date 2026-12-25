use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::{LayoutEdit, LayoutStore};
use crate::domain::Layout;
use crate::guide::{self, Guide, GuideChange, GuideError, GuideStore};

#[derive(Clone)]
pub struct SqlxPortalRepository {
    pool: MySqlPool,
}

impl SqlxPortalRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn decode_layout(raw: &str) -> Result<Layout, String> {
    serde_json::from_str(raw).map_err(|error| error.to_string())
}

#[async_trait]
impl LayoutStore for SqlxPortalRepository {
    async fn layout(&self, user_id: i64) -> Result<Layout, String> {
        let raw =
            sqlx::query("SELECT CAST(layout AS CHAR) FROM portal_preferences WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| error.to_string())?;
        let Some(row) = raw else {
            return Ok(Layout::default());
        };
        let raw = row
            .try_get::<Option<String>, _>(0)
            .map_err(|error| error.to_string())?
            .unwrap_or_else(|| "{}".to_string());
        decode_layout(&raw)
    }

    async fn update_layout(&self, user_id: i64, edit: LayoutEdit) -> Result<Layout, String> {
        sqlx::query("INSERT IGNORE INTO portal_preferences (user_id, layout) VALUES (?, '{}')")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;

        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let raw = sqlx::query(
            "SELECT CAST(layout AS CHAR) FROM portal_preferences WHERE user_id = ? FOR UPDATE",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let raw = raw
            .try_get::<Option<String>, _>(0)
            .map_err(|error| error.to_string())?
            .unwrap_or_else(|| "{}".to_string());
        let current = decode_layout(&raw)?;
        let next = edit(current)?;
        let encoded = serde_json::to_string(&next).map_err(|error| error.to_string())?;
        sqlx::query("UPDATE portal_preferences SET layout = ? WHERE user_id = ?")
            .bind(encoded)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(next)
    }
}

fn storage(error: sqlx::Error) -> GuideError {
    GuideError::Storage(error.to_string())
}

#[async_trait]
impl GuideStore for SqlxPortalRepository {
    async fn guide(&self, user_id: i64) -> Result<Guide, String> {
        let row =
            sqlx::query("SELECT CAST(guide AS CHAR) FROM portal_preferences WHERE user_id = ?")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(Guide::default());
        };
        let raw = row
            .try_get::<Option<String>, _>(0)
            .map_err(|error| error.to_string())?;
        guide::decode(raw.as_deref())
    }

    async fn change_guide(&self, user_id: i64, change: GuideChange) -> Result<Guide, GuideError> {
        sqlx::query("INSERT IGNORE INTO portal_preferences (user_id, layout) VALUES (?, '{}')")
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;

        let mut tx = self.pool.begin().await.map_err(storage)?;
        let row = sqlx::query(
            "SELECT CAST(guide AS CHAR) FROM portal_preferences WHERE user_id = ? FOR UPDATE",
        )
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(storage)?;
        let raw = row.try_get::<Option<String>, _>(0).map_err(storage)?;
        let current = guide::decode(raw.as_deref()).map_err(GuideError::Storage)?;
        // Returning here drops the transaction, which rolls it back.
        let next = guide::apply(current, change).map_err(GuideError::Rejected)?;
        let encoded =
            serde_json::to_string(&next).map_err(|error| GuideError::Storage(error.to_string()))?;
        sqlx::query("UPDATE portal_preferences SET guide = ? WHERE user_id = ?")
            .bind(encoded)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(storage)?;
        tx.commit().await.map_err(storage)?;
        Ok(next)
    }
}
