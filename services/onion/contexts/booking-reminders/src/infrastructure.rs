use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ReminderRepository;
use crate::domain::{Reminder, ReminderInput};

#[derive(Clone)]
pub struct SqlxReminderRepository {
    pool: MySqlPool,
}

impl SqlxReminderRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl ReminderRepository for SqlxReminderRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Reminder>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    appointment_id, type, CAST(scheduled_at AS DATETIME) AS scheduled_at, CAST(sent_at AS DATETIME) AS sent_at, CAST(created_at AS DATETIME) AS created_at \
             FROM booking_reminders WHERE business_id = ? \
             ORDER BY booking_reminders.scheduled_at DESC, id DESC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Reminder {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                appointment_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                reminder_type: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                scheduled_at: row
                    .try_get::<Option<NaiveDateTime>, _>(5)
                    .map_err(|e| e.to_string())?,
                sent_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn appointment_exists(
        &self,
        business_id: i64,
        appointment_id: i64,
    ) -> Result<bool, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM booking_appointments WHERE id = ? AND business_id = ?",
        )
        .bind(appointment_id)
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count > 0)
    }

    async fn create(&self, business_id: i64, input: &ReminderInput) -> Result<i64, String> {
        let parsed = DateTime::parse_from_rfc3339(&input.scheduled_at)
            .map_err(|error| error.to_string())?
            .with_timezone(&Utc)
            .naive_utc();
        let result = sqlx::query(
            "INSERT INTO booking_reminders (owner_id, business_id, appointment_id, type, scheduled_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(input.appointment_id)
        .bind(&input.reminder_type)
        .bind(parsed)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }
}
