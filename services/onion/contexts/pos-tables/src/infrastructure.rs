use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::TableRepository;
use crate::domain::{Table, TableError, TableInput, TableUpdateInput};

#[derive(Clone)]
pub struct SqlxTableRepository {
    pool: MySqlPool,
}

impl SqlxTableRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn location_exists(&self, business_id: i64, id: i64) -> Result<bool, TableError> {
        if business_id <= 0 || id <= 0 {
            return Ok(false);
        }
        let row = sqlx::query_scalar::<_, i64>(
            "SELECT EXISTS(SELECT 1 FROM pos_locations WHERE business_id = ? AND id = ?)",
        )
        .bind(business_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| TableError::Other(error.to_string()))?;
        Ok(row != 0)
    }
}

#[async_trait]
impl TableRepository for SqlxTableRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Table>, TableError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    location_id, name, capacity, status, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM pos_tables WHERE business_id = ? ORDER BY name",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| TableError::Other(error.to_string()))?;
        let mut tables = Vec::with_capacity(rows.len());
        for row in rows {
            tables.push(Table {
                id: row
                    .try_get(0)
                    .map_err(|e| TableError::Other(e.to_string()))?,
                owner_id: row
                    .try_get(1)
                    .map_err(|e| TableError::Other(e.to_string()))?,
                business_id: row
                    .try_get(2)
                    .map_err(|e| TableError::Other(e.to_string()))?,
                location_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| TableError::Other(e.to_string()))?,
                label: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| TableError::Other(e.to_string()))?
                    .unwrap_or_default(),
                seats: row
                    .try_get::<Option<i32>, _>(5)
                    .map_err(|e| TableError::Other(e.to_string()))?
                    .unwrap_or(0),
                status: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| TableError::Other(e.to_string()))?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| TableError::Other(e.to_string()))?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| TableError::Other(e.to_string()))?,
            });
        }
        Ok(tables)
    }

    async fn create(&self, input: &TableInput) -> Result<i64, TableError> {
        if let Some(location_id) = input.location_id {
            if location_id > 0 && !self.location_exists(input.business_id, location_id).await? {
                return Err(TableError::LocationNotFound);
            }
        }
        let result = sqlx::query(
            "INSERT INTO pos_tables (owner_id, business_id, location_id, name, capacity, status) \
             VALUES (?, ?, ?, ?, ?, 'available')",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(input.location_id)
        .bind(&input.label)
        .bind(input.seats)
        .execute(&self.pool)
        .await
        .map_err(|error| TableError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &TableUpdateInput) -> Result<(), TableError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        if let Some(location_id) = input.location_id {
            if location_id > 0 && !self.location_exists(business_id, location_id).await? {
                return Err(TableError::LocationNotFound);
            }
        }
        let status = if input.status.is_empty() {
            None
        } else {
            Some(input.status.as_str())
        };
        let result = sqlx::query(
            "UPDATE pos_tables SET location_id = ?, name = ?, capacity = ?, status = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(input.location_id)
        .bind(&input.label)
        .bind(input.seats)
        .bind(status)
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| TableError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query_scalar::<_, i64>(
                "SELECT EXISTS(SELECT 1 FROM pos_tables WHERE id = ? AND business_id = ?)",
            )
            .bind(input.id)
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| TableError::Other(error.to_string()))?;
            if exists == 0 {
                return Err(TableError::NotFound);
            }
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), TableError> {
        sqlx::query("DELETE FROM pos_tables WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| TableError::Other(error.to_string()))?;
        Ok(())
    }
}
