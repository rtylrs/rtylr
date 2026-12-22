use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CalendarRepository;
use crate::domain::CalendarAppointment;

#[derive(Clone)]
pub struct SqlxCalendarRepository {
    pool: MySqlPool,
}

impl SqlxCalendarRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_calendar_boundary(value: &str, upper_bound: bool) -> Result<NaiveDateTime, String> {
    if let Ok(timestamp) = DateTime::parse_from_rfc3339(value) {
        return Ok(timestamp.with_timezone(&Utc).naive_utc());
    }
    if let Ok(day) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        let day = if upper_bound {
            day.succ_opt()
                .ok_or_else(|| format!("calendar date {value:?} is out of range"))?
        } else {
            day
        };
        return Ok(day.and_hms_opt(0, 0, 0).expect("midnight is a valid time"));
    }
    Err(format!(
        "calendar time {value:?} must be RFC3339 or YYYY-MM-DD"
    ))
}

fn format_timestamp(value: NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[async_trait]
impl CalendarRepository for SqlxCalendarRepository {
    async fn fetch_appointments(
        &self,
        business_id: i64,
        from: &str,
        to: &str,
    ) -> Result<Vec<CalendarAppointment>, String> {
        let from_time = parse_calendar_boundary(from, false)?;
        let to_time = parse_calendar_boundary(to, true)?;
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), service_id, customer_name, start_time, end_time, \
                    status, CAST(business_id AS SIGNED) \
             FROM booking_appointments \
             WHERE business_id = ? AND start_time >= ? AND start_time < ? \
             ORDER BY start_time ASC, id ASC LIMIT 100",
        )
        .bind(business_id)
        .bind(from_time)
        .bind(to_time)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut appointments = Vec::with_capacity(rows.len());
        for row in rows {
            appointments.push(CalendarAppointment {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                service_id: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                customer_name: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                start_time: format_timestamp(
                    row.try_get::<NaiveDateTime, _>(3)
                        .map_err(|e| e.to_string())?,
                ),
                end_time: format_timestamp(
                    row.try_get::<NaiveDateTime, _>(4)
                        .map_err(|e| e.to_string())?,
                ),
                status: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                business_id: row.try_get::<i64, _>(6).map_err(|e| e.to_string())?,
            });
        }
        Ok(appointments)
    }
}
