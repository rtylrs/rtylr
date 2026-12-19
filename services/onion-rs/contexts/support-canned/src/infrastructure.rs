use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CannedResponseRepository;
use crate::domain::{CannedResponse, CannedResponseInput};

#[derive(Clone)]
pub struct SqlxCannedResponseRepository {
    pool: MySqlPool,
}

impl SqlxCannedResponseRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[async_trait]
impl CannedResponseRepository for SqlxCannedResponseRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<CannedResponse>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), name, body, category, \
                    shortcut, CAST(created_at AS DATETIME) AS created_at \
             FROM support_canned_responses WHERE business_id = ? \
             ORDER BY name ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(CannedResponse {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
                body: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                category: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                shortcut: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(&self, input: &CannedResponseInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO support_canned_responses (business_id, name, body, category, shortcut) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(input.business_id)
        .bind(&input.name)
        .bind(&input.body)
        .bind(optional(&input.category))
        .bind(optional(&input.shortcut))
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &CannedResponseInput,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE support_canned_responses SET name = ?, body = ?, category = ?, shortcut = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(&input.body)
        .bind(optional(&input.category))
        .bind(optional(&input.shortcut))
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM support_canned_responses WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
