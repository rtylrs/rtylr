use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::TrainingRepository;
use crate::domain::{TrainingCourse, TrainingCourseInput};

#[derive(Clone)]
pub struct SqlxTrainingRepository {
    pool: MySqlPool,
}

impl SqlxTrainingRepository {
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
impl TrainingRepository for SqlxTrainingRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<TrainingCourse>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, description, CAST(duration_hours AS CHAR), CAST(is_required AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM hr_training_courses WHERE business_id = ? ORDER BY name ASC, id ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let duration_hours = row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| e.to_string())?
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.0);
            items.push(TrainingCourse {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                description: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                duration_hours,
                is_required: row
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

    async fn create(&self, business_id: i64, input: &TrainingCourseInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO hr_training_courses \
               (owner_id, business_id, name, description, duration_hours, is_required) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(format!("{:.1}", input.duration_hours))
        .bind(input.is_required)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }
}
