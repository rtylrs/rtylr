use async_trait::async_trait;
use chrono::NaiveDateTime;
use onion_platform::booking_outbox::format_rfc3339_nano;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::OneOnOneRepository;
use crate::domain::{parse_scheduled_at, OneOnOne, OneOnOneError, OneOnOneInput};

#[derive(Clone)]
pub struct SqlxOneOnOneRepository {
    pool: MySqlPool,
}

impl SqlxOneOnOneRepository {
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

fn zero_time() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|day| day.and_hms_opt(0, 0, 0))
        .expect("year 1 midnight is valid")
}

async fn require_staff(
    pool: &MySqlPool,
    business_id: i64,
    manager_id: i64,
    staff_id: i64,
) -> Result<(), OneOnOneError> {
    let mut unique = vec![manager_id];
    if staff_id != manager_id {
        unique.push(staff_id);
    }
    let placeholders = if unique.len() == 1 { "?" } else { "?, ?" };
    let query =
        format!("SELECT COUNT(*) FROM hr_staff WHERE business_id = ? AND id IN ({placeholders})");
    let mut request = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
    for id in &unique {
        request = request.bind(*id);
    }
    let row = request
        .fetch_one(pool)
        .await
        .map_err(|error| OneOnOneError::Other(error.to_string()))?;
    let found = row
        .try_get::<i64, _>(0)
        .map_err(|e| OneOnOneError::Other(e.to_string()))?;
    if found != unique.len() as i64 {
        return Err(OneOnOneError::StaffNotFound);
    }
    Ok(())
}

#[async_trait]
impl OneOnOneRepository for SqlxOneOnOneRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<OneOnOne>, OneOnOneError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(manager_id AS SIGNED), CAST(staff_id AS SIGNED), CAST(scheduled_at AS DATETIME) AS scheduled_at, notes, \
                    CAST(action_items AS CHAR), status, CAST(created_at AS DATETIME) AS created_at \
             FROM hr_one_on_ones WHERE business_id = ? \
             ORDER BY hr_one_on_ones.scheduled_at DESC, id DESC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| OneOnOneError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(OneOnOne {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                manager_id: row
                    .try_get::<i64, _>(3)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                staff_id: row
                    .try_get::<i64, _>(4)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                scheduled_at: row
                    .try_get::<Option<NaiveDateTime>, _>(5)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
                notes: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?
                    .unwrap_or_default(),
                action_items: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(8)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?
                    .unwrap_or_default(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| OneOnOneError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(&self, business_id: i64, input: &OneOnOneInput) -> Result<i64, OneOnOneError> {
        let status = if input.status.is_empty() {
            "scheduled".to_string()
        } else {
            input.status.clone()
        };
        let action_items = if input.action_items.is_empty() {
            "[]".to_string()
        } else {
            input.action_items.clone()
        };
        require_staff(&self.pool, business_id, input.manager_id, input.staff_id).await?;
        let scheduled_at = parse_scheduled_at(&input.scheduled_at).unwrap_or_else(zero_time);
        let result = sqlx::query(
            "INSERT INTO hr_one_on_ones \
               (owner_id, business_id, manager_id, staff_id, scheduled_at, notes, action_items, status) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(input.manager_id)
        .bind(input.staff_id)
        .bind(scheduled_at)
        .bind(optional(&input.notes))
        .bind(action_items)
        .bind(status)
        .execute(&self.pool)
        .await
        .map_err(|error| OneOnOneError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }
}

pub fn format_timestamp(value: Option<NaiveDateTime>) -> String {
    value
        .map(|time| format_rfc3339_nano(time.and_utc()))
        .unwrap_or_default()
}
