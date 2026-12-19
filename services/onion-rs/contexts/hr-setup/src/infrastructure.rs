use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SetupRepository;
use crate::domain::SetupStep;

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
    async fn list_setup_steps(&self, business_id: i64) -> Result<Vec<SetupStep>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    step_key, CAST(completed_at AS DATETIME) \
             FROM hr_setup_steps WHERE business_id = ? ORDER BY id ASC LIMIT 500",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut steps = Vec::with_capacity(rows.len());
        for row in rows {
            steps.push(SetupStep {
                id: row.try_get(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get(1).map_err(|e| e.to_string())?,
                business_id: row.try_get(2).map_err(|e| e.to_string())?,
                step_key: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                completed_at: row.try_get(4).map_err(|e| e.to_string())?,
            });
        }
        Ok(steps)
    }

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
