use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::TerminalRepository;
use crate::domain::{Branches, Terminal, TerminalError, TerminalInput, TerminalUpdateInput};

#[derive(Clone)]
pub struct SqlxTerminalRepository {
    pool: MySqlPool,
}

impl SqlxTerminalRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn location_found(&self, business_id: i64, id: i64) -> Result<bool, String> {
        if business_id <= 0 || id <= 0 {
            return Ok(false);
        }
        let row = sqlx::query(
            "SELECT CAST(EXISTS( \
               SELECT 1 FROM pos_locations WHERE business_id = ? AND id = ? \
             ) AS SIGNED)",
        )
        .bind(business_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(row
            .try_get::<i64, _>(0)
            .map_err(|error| error.to_string())?
            != 0)
    }
}

#[async_trait]
impl TerminalRepository for SqlxTerminalRepository {
    async fn list(
        &self,
        business_id: i64,
        branches: &Branches,
    ) -> Result<Vec<Terminal>, TerminalError> {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), CAST(branch_id AS SIGNED), \
                    name, device_id, CAST(is_active AS SIGNED), CAST(last_seen_at AS DATETIME) AS last_seen_at, CAST(created_at AS DATETIME) AS created_at \
             FROM pos_terminals WHERE business_id = ",
        );
        query.push_bind(business_id);
        if let Branches::Only(ids) = branches {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            query.push(" AND branch_id IN (");
            let mut list = query.separated(",");
            for id in ids {
                list.push_bind(*id);
            }
            query.push(")");
        }
        query.push(" ORDER BY name");
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| TerminalError::Other(error.to_string()))?;
        let mut terminals = Vec::with_capacity(rows.len());
        for row in rows {
            terminals.push(Terminal {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                branch_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                device_id: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                is_active: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| TerminalError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                last_seen_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| TerminalError::Other(e.to_string()))?,
            });
        }
        Ok(terminals)
    }

    async fn create(&self, input: &TerminalInput) -> Result<i64, TerminalError> {
        if input.branch_id > 0 {
            let exists = self
                .location_found(input.business_id, input.branch_id)
                .await
                .map_err(TerminalError::Other)?;
            if !exists {
                return Err(TerminalError::LocationNotFound);
            }
        }
        let result = sqlx::query(
            "INSERT INTO pos_terminals (business_id, branch_id, name, device_id, is_active) \
             VALUES (?, ?, ?, ?, TRUE)",
        )
        .bind(input.business_id)
        .bind(input.branch_id)
        .bind(&input.name)
        .bind(input.device_id.as_deref())
        .execute(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &TerminalUpdateInput) -> Result<(), TerminalError> {
        if input.branch_id > 0 {
            let exists = self
                .location_found(input.business_id, input.branch_id)
                .await
                .map_err(TerminalError::Other)?;
            if !exists {
                return Err(TerminalError::LocationNotFound);
            }
        }
        // A NULL expected location matches any, so updates without one behave as before.
        let result = sqlx::query(
            "UPDATE pos_terminals SET branch_id = ?, name = ?, device_id = ?, is_active = ? \
             WHERE id = ? AND business_id = ? AND (? IS NULL OR branch_id = ?)",
        )
        .bind(input.branch_id)
        .bind(&input.name)
        .bind(input.device_id.as_deref())
        .bind(input.is_active)
        .bind(input.id)
        .bind(input.business_id)
        .bind(input.expected_branch_id)
        .bind(input.expected_branch_id)
        .execute(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            let row = sqlx::query(
                "SELECT CAST(EXISTS( \
                   SELECT 1 FROM pos_terminals WHERE id = ? AND business_id = ? \
                     AND (? IS NULL OR branch_id = ?) \
                 ) AS SIGNED)",
            )
            .bind(input.id)
            .bind(input.business_id)
            .bind(input.expected_branch_id)
            .bind(input.expected_branch_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| TerminalError::Other(error.to_string()))?;
            let exists = row
                .try_get::<i64, _>(0)
                .map_err(|e| TerminalError::Other(e.to_string()))?;
            if exists == 0 {
                return Err(TerminalError::TerminalNotFound);
            }
        }
        Ok(())
    }

    async fn heartbeat(&self, terminal_id: i64, business_id: i64) -> Result<(), TerminalError> {
        let result = sqlx::query(
            "UPDATE pos_terminals SET last_seen_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(terminal_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(TerminalError::TerminalNotFound);
        }
        Ok(())
    }

    async fn location_exists(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<bool, TerminalError> {
        self.location_found(business_id, location_id)
            .await
            .map_err(TerminalError::Other)
    }

    async fn branch_of(
        &self,
        business_id: i64,
        terminal_id: i64,
    ) -> Result<Option<i64>, TerminalError> {
        sqlx::query_scalar::<_, i64>(
            "SELECT CAST(branch_id AS SIGNED) FROM pos_terminals WHERE id = ? AND business_id = ?",
        )
        .bind(terminal_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| TerminalError::Other(error.to_string()))
    }

    async fn team_locations(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<Vec<i64>>, TerminalError> {
        onion_pos_access::infrastructure::till_location_ids(&self.pool, business_id, user_id)
            .await
            .map_err(|error| TerminalError::Other(error.to_string()))
    }
}
