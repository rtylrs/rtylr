use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::SetupRepository;
use crate::domain::{HrConfigState, SetupStep};

#[derive(Clone)]
pub struct SqlxSetupRepository {
    pool: MySqlPool,
}

impl SqlxSetupRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn config_state_from_row(row: &sqlx::mysql::MySqlRow) -> Result<HrConfigState, String> {
    Ok(HrConfigState {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row
            .try_get::<Option<i64>, _>(1)
            .map_err(|e| e.to_string())?
            .unwrap_or(0),
        business_id: row
            .try_get::<Option<i64>, _>(2)
            .map_err(|e| e.to_string())?
            .unwrap_or(0),
        setup_completed_at: row
            .try_get::<Option<NaiveDateTime>, _>(3)
            .map_err(|e| e.to_string())?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(4)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(5)
            .map_err(|e| e.to_string())?,
    })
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
        completed_at: NaiveDateTime,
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

    async fn get_hr_config_state(&self, business_id: i64) -> Result<Option<HrConfigState>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(business_id AS SIGNED), CAST(setup_completed_at AS DATETIME), \
                    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME) \
             FROM hr_configs WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        match row {
            Some(row) => config_state_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn upsert_hr_config_state(
        &self,
        business_id: i64,
        setup_completed_at: Option<NaiveDateTime>,
    ) -> Result<HrConfigState, String> {
        sqlx::query(
            "INSERT INTO hr_configs (owner_id, business_id, setup_completed_at) \
             VALUES (?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
              setup_completed_at = COALESCE(VALUES(setup_completed_at), setup_completed_at), \
              updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(setup_completed_at)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        self.get_hr_config_state(business_id)
            .await?
            .ok_or_else(|| "hr config not found".to_string())
    }

    async fn get_payroll_period(&self, business_id: i64) -> Result<Option<String>, String> {
        let row = sqlx::query("SELECT period_type FROM hr_payroll_config WHERE business_id = ?")
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let period = row
            .try_get::<Option<String>, _>(0)
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        if period.is_empty() {
            Ok(None)
        } else {
            Ok(Some(period))
        }
    }
}
