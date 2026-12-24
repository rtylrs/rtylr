use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ResourceRepository;
use crate::domain::{Resource, ResourceInput};

#[derive(Clone)]
pub struct SqlxResourceRepository {
    pool: MySqlPool,
}

impl SqlxResourceRepository {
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
impl ResourceRepository for SqlxResourceRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Resource>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, type, capacity, CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM booking_resources WHERE business_id = ? ORDER BY name ASC, id ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Resource {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                resource_type: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                capacity: row
                    .try_get::<Option<i32>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                is_active: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(&self, business_id: i64, input: &ResourceInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO booking_resources (owner_id, business_id, name, type, capacity, is_active) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.resource_type))
        .bind(input.capacity)
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, business_id: i64, id: i64, input: &ResourceInput) -> Result<(), String> {
        sqlx::query(
            "UPDATE booking_resources SET name = ?, type = ?, capacity = ?, is_active = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.resource_type))
        .bind(input.capacity)
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM booking_resources WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
