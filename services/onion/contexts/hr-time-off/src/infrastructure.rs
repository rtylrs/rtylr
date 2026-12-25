use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::TimeOffRepository;
use crate::domain::{TimeOffApprovalInput, TimeOffError, TimeOffInput, TimeOffRef, TimeOffRequest};

#[derive(Clone)]
pub struct SqlxTimeOffRepository {
    pool: MySqlPool,
}

impl SqlxTimeOffRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> TimeOffError {
    TimeOffError::Other(error.to_string())
}

fn parse_date_field(raw: Option<String>) -> Option<NaiveDate> {
    let text = raw?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

fn parse_input_date(raw: &str) -> Result<String, TimeOffError> {
    if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return Ok(date.format("%Y-%m-%d").to_string());
    }
    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Ok(datetime.date_naive().format("%Y-%m-%d").to_string());
    }
    Err(other(format!("invalid date: {raw}")))
}

fn nullable_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[async_trait]
impl TimeOffRepository for SqlxTimeOffRepository {
    async fn list_time_off_requests(
        &self,
        business_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError> {
        self.list_requests(business_id, None).await
    }

    async fn list_time_off_requests_for_user(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError> {
        self.list_requests(business_id, Some(user_id)).await
    }

    async fn staff_belongs_to_user(
        &self,
        business_id: i64,
        user_id: i64,
        staff_id: i64,
    ) -> Result<bool, TimeOffError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hr_staff WHERE id = ? AND business_id = ? AND user_id = ?",
        )
        .bind(staff_id)
        .bind(business_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        Ok(count > 0)
    }

    async fn create_time_off_request(&self, input: &TimeOffInput) -> Result<i64, TimeOffError> {
        let exists = sqlx::query("SELECT 1 FROM hr_staff WHERE id = ? AND business_id = ? LIMIT 1")
            .bind(input.staff_id)
            .bind(input.business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        if exists.is_none() {
            return Err(TimeOffError::StaffNotFound);
        }
        let start_date = parse_input_date(&input.start_date)?;
        let end_date = parse_input_date(&input.end_date)?;
        let result = sqlx::query(
            "INSERT INTO hr_time_off_requests \
             (owner_id, business_id, staff_id, type, start_date, end_date, days_count, reason, notes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(input.staff_id)
        .bind(&input.request_type)
        .bind(start_date)
        .bind(end_date)
        .bind(format!("{}", input.days_count))
        .bind(nullable_text(&input.reason))
        .bind(nullable_text(&input.notes))
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(result.last_insert_id() as i64)
    }

    async fn approve_time_off_request(
        &self,
        business_id: i64,
        input: &TimeOffApprovalInput,
    ) -> Result<(), TimeOffError> {
        let result = sqlx::query(
            "UPDATE hr_time_off_requests \
             SET status = ?, approved_by = ?, approved_at = NOW(), \
                 notes = COALESCE(?, notes), updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(&input.status)
        .bind(if input.approved_by != 0 {
            Some(input.approved_by)
        } else {
            None
        })
        .bind(nullable_text(&input.notes))
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(TimeOffError::NotPending);
        }
        Ok(())
    }

    async fn time_off_notice_ref(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<TimeOffRef, TimeOffError> {
        let row = sqlx::query(
            "SELECT CAST(t.id AS SIGNED), CAST(t.type AS CHAR), CAST(t.start_date AS CHAR), \
                    CAST(t.end_date AS CHAR), t.reason, CAST(s.user_id AS SIGNED) \
             FROM hr_time_off_requests t \
             LEFT JOIN hr_staff s ON s.id = t.staff_id AND s.business_id = t.business_id \
             WHERE t.id = ? AND t.business_id = ? LIMIT 1",
        )
        .bind(id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(TimeOffError::NotPending);
        };
        Ok(TimeOffRef {
            id: row
                .try_get::<Option<i64>, _>(0)
                .map_err(other)?
                .unwrap_or(0),
            request_type: row
                .try_get::<Option<String>, _>(1)
                .map_err(other)?
                .unwrap_or_default(),
            start_date: row
                .try_get::<Option<String>, _>(2)
                .map_err(other)?
                .unwrap_or_default(),
            end_date: row
                .try_get::<Option<String>, _>(3)
                .map_err(other)?
                .unwrap_or_default(),
            reason: row
                .try_get::<Option<String>, _>(4)
                .map_err(other)?
                .unwrap_or_default(),
            staff_user_id: row
                .try_get::<Option<i64>, _>(5)
                .map_err(other)?
                .unwrap_or(0),
        })
    }
}

impl SqlxTimeOffRepository {
    async fn list_requests(
        &self,
        business_id: i64,
        only_user_id: Option<i64>,
    ) -> Result<Vec<TimeOffRequest>, TimeOffError> {
        // Joining from the user's own staff rows keeps their list off the whole business's.
        let (join, filter) = if only_user_id.is_some() {
            ("JOIN", "AND s.user_id = ?")
        } else {
            ("LEFT JOIN", "")
        };
        let query = format!(
            "SELECT CAST(t.id AS SIGNED), CAST(t.owner_id AS SIGNED), CAST(t.business_id AS SIGNED), \
                    CAST(t.staff_id AS SIGNED), \
                    CAST(COALESCE(TRIM(CONCAT(s.first_name, ' ', s.last_name)), '') AS CHAR), \
                    CAST(t.type AS CHAR), CAST(t.start_date AS CHAR), CAST(t.end_date AS CHAR), \
                    CAST(t.days_count AS DOUBLE), CAST(t.status AS CHAR), t.reason, \
                    CAST(t.approved_by AS SIGNED), CAST(t.approved_at AS DATETIME) AS approved_at, t.notes, CAST(t.created_at AS DATETIME) AS created_at, CAST(t.updated_at AS DATETIME) AS updated_at \
             FROM hr_time_off_requests t \
             {join} hr_staff s ON s.id = t.staff_id AND s.business_id = t.business_id \
             WHERE t.business_id = ? {filter} \
             ORDER BY t.created_at DESC, t.id DESC LIMIT 500"
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        if let Some(user_id) = only_user_id {
            query = query.bind(user_id);
        }
        let rows = query.fetch_all(&self.pool).await.map_err(other)?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in rows {
            requests.push(TimeOffRequest {
                id: row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(other)?
                    .unwrap_or(0),
                owner_id: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(other)?
                    .unwrap_or(0),
                business_id: row
                    .try_get::<Option<i64>, _>(2)
                    .map_err(other)?
                    .unwrap_or(0),
                staff_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(other)?
                    .unwrap_or(0),
                staff_name: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(other)?
                    .unwrap_or_default(),
                request_type: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(other)?
                    .unwrap_or_default(),
                start_date: parse_date_field(row.try_get::<Option<String>, _>(6).map_err(other)?),
                end_date: parse_date_field(row.try_get::<Option<String>, _>(7).map_err(other)?),
                days_count: row
                    .try_get::<Option<f64>, _>(8)
                    .map_err(other)?
                    .unwrap_or(0.0),
                status: row
                    .try_get::<Option<String>, _>(9)
                    .map_err(other)?
                    .unwrap_or_default(),
                reason: row
                    .try_get::<Option<String>, _>(10)
                    .map_err(other)?
                    .unwrap_or_default(),
                approved_by: row
                    .try_get::<Option<i64>, _>(11)
                    .map_err(other)?
                    .unwrap_or(0),
                approved_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
                notes: row
                    .try_get::<Option<String>, _>(13)
                    .map_err(other)?
                    .unwrap_or_default(),
                created_at: row.try_get::<Option<NaiveDateTime>, _>(14).map_err(other)?,
                updated_at: row.try_get::<Option<NaiveDateTime>, _>(15).map_err(other)?,
            });
        }
        Ok(requests)
    }
}

#[cfg(test)]
mod list_tests;
