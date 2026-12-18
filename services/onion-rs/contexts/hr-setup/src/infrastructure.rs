use async_trait::async_trait;
use sqlx::mysql::MySqlPool;

use crate::application::SetupRepository;

#[derive(Clone)]
pub struct SqlxSetupRepository {
    pool: MySqlPool,
}

impl SqlxSetupRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl SetupRepository for SqlxSetupRepository {
    async fn upsert_setup_step(
        &self,
        business_id: i64,
        step_key: &str,
        completed_at: chrono::NaiveDateTime,
    ) -> Result<(), String> {
        sqlx::query(
            "INSERT INTO hr_setup_steps (owner_id, business_id, step_key, completed_at) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE completed_at = VALUES(completed_at)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(step_key)
        .bind(completed_at)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
