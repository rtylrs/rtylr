use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ReviewRepository;
use crate::domain::{Review, ReviewError, ReviewInput};

#[derive(Clone)]
pub struct SqlxReviewRepository {
    pool: MySqlPool,
}

impl SqlxReviewRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_rating(raw: Option<String>) -> f64 {
    raw.and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn nullable_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

async fn require_staff(
    pool: &MySqlPool,
    business_id: i64,
    staff_id: i64,
    reviewer_id: i64,
) -> Result<(), ReviewError> {
    let mut unique = HashSet::new();
    unique.insert(staff_id);
    if reviewer_id != 0 {
        unique.insert(reviewer_id);
    }
    let ids: Vec<i64> = unique.into_iter().collect();
    let placeholders = vec!["?"; ids.len()].join(",");
    let query =
        format!("SELECT COUNT(*) FROM hr_staff WHERE business_id = ? AND id IN ({placeholders})");
    let mut request = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
    for id in &ids {
        request = request.bind(*id);
    }
    let row = request
        .fetch_one(pool)
        .await
        .map_err(|error| ReviewError::Other(error.to_string()))?;
    let found = row
        .try_get::<i64, _>(0)
        .map_err(|e| ReviewError::Other(e.to_string()))?;
    if found != ids.len() as i64 {
        return Err(ReviewError::StaffNotFound);
    }
    Ok(())
}

#[async_trait]
impl ReviewRepository for SqlxReviewRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Review>, ReviewError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(staff_id AS SIGNED), reviewer_id, period, CAST(rating AS CHAR), \
                    CAST(goals_rating AS CHAR), CAST(values_rating AS CHAR), \
                    CAST(skills_rating AS CHAR), notes, status, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_reviews WHERE business_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT 500",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ReviewError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Review {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
                staff_id: row
                    .try_get::<i64, _>(3)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
                reviewer_id: row
                    .try_get::<Option<i64>, _>(4)
                    .map_err(|e| ReviewError::Other(e.to_string()))?
                    .unwrap_or(0),
                period: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| ReviewError::Other(e.to_string()))?
                    .unwrap_or_default(),
                rating: parse_rating(
                    row.try_get::<Option<String>, _>(6)
                        .map_err(|e| ReviewError::Other(e.to_string()))?,
                ),
                goals_rating: parse_rating(
                    row.try_get::<Option<String>, _>(7)
                        .map_err(|e| ReviewError::Other(e.to_string()))?,
                ),
                values_rating: parse_rating(
                    row.try_get::<Option<String>, _>(8)
                        .map_err(|e| ReviewError::Other(e.to_string()))?,
                ),
                skills_rating: parse_rating(
                    row.try_get::<Option<String>, _>(9)
                        .map_err(|e| ReviewError::Other(e.to_string()))?,
                ),
                notes: row
                    .try_get::<Option<String>, _>(10)
                    .map_err(|e| ReviewError::Other(e.to_string()))?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(11)
                    .map_err(|e| ReviewError::Other(e.to_string()))?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(12)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(13)
                    .map_err(|e| ReviewError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(&self, business_id: i64, input: &ReviewInput) -> Result<i64, ReviewError> {
        let status = if input.status.is_empty() {
            "draft"
        } else {
            input.status.as_str()
        };
        require_staff(&self.pool, business_id, input.staff_id, input.reviewer_id).await?;
        let reviewer_id = if input.reviewer_id != 0 {
            Some(input.reviewer_id)
        } else {
            None
        };
        let result = sqlx::query(
            "INSERT INTO hr_reviews \
               (owner_id, business_id, staff_id, reviewer_id, period, rating, goals_rating, \
                values_rating, skills_rating, notes, status) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(input.staff_id)
        .bind(reviewer_id)
        .bind(nullable_text(&input.period))
        .bind(input.rating.to_string())
        .bind(input.goals_rating.to_string())
        .bind(input.values_rating.to_string())
        .bind(input.skills_rating.to_string())
        .bind(nullable_text(&input.notes))
        .bind(status)
        .execute(&self.pool)
        .await
        .map_err(|error| ReviewError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }
}
