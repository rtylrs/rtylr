use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::FloorRepository;
use crate::domain::{Floor, FloorInput, FloorUpdateInput};

#[derive(Clone)]
pub struct SqlxFloorRepository {
    pool: MySqlPool,
}

impl SqlxFloorRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl FloorRepository for SqlxFloorRepository {
    async fn list(&self, business_id: i64, branch_id: i64) -> Result<Vec<Floor>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), CAST(branch_id AS SIGNED), \
                    name, CAST(sort_order AS SIGNED), CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM pos_floors \
             WHERE business_id = ? AND branch_id = ? AND is_active = TRUE \
             ORDER BY sort_order LIMIT 200",
        )
        .bind(business_id)
        .bind(branch_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut floors = Vec::with_capacity(rows.len());
        for row in rows {
            floors.push(Floor {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                branch_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                sort_order: row
                    .try_get::<Option<i64>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0) as i32,
                is_active: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(floors)
    }

    async fn create(&self, input: &FloorInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO pos_floors (business_id, branch_id, name, sort_order, is_active) \
             VALUES (?, ?, ?, ?, TRUE)",
        )
        .bind(input.business_id)
        .bind(input.branch_id)
        .bind(&input.name)
        .bind(input.sort_order)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &FloorUpdateInput) -> Result<(), String> {
        sqlx::query(
            "UPDATE pos_floors SET name = ?, sort_order = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(input.sort_order)
        .bind(input.id)
        .bind(input.business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("UPDATE pos_floors SET is_active = FALSE WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
