use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ShiftRepository;
use crate::domain::{
    parse_date_strict, trim_seconds, AvailabilityRecord, BreakRecord, ListAvailabilityParams,
    ListBreaksParams, ListShiftsParams, MyScheduleShift, ShiftAssignmentRecord, ShiftError,
    ShiftRecord, StartBreakInput, NO_DAY_OF_WEEK,
};

const SHIFT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), staff_id, department_id, CAST(date AS CHAR), \
    CAST(start_time AS CHAR), CAST(end_time AS CHAR), break_duration_minutes, status, \
    CAST(clock_in_at AS DATETIME), CAST(clock_out_at AS DATETIME), \
    CAST(hours_worked AS CHAR), CAST(overtime_hours AS CHAR), \
    notes, location_id, name, color, CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const ASSIGNMENT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(shift_id AS SIGNED), \
    CAST(date AS CHAR), status, CAST(published AS SIGNED), \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const AVAILABILITY_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(staff_id AS SIGNED), CAST(day_of_week AS SIGNED), \
    CAST(specific_date AS CHAR), CAST(start_time AS CHAR), CAST(end_time AS CHAR), \
    CAST(is_available AS SIGNED), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const BREAK_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(staff_id AS SIGNED), \
    staff_name, break_type, CAST(started_at AS DATETIME), CAST(ended_at AS DATETIME), \
    CAST(duration_minutes AS SIGNED), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxShiftRepository {
    pool: MySqlPool,
}

impl SqlxShiftRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> ShiftError {
    ShiftError::Other(error.to_string())
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn optional_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn parse_optional_date(value: &str) -> Option<NaiveDate> {
    if value.is_empty() {
        return None;
    }
    parse_date_strict(value)
}

fn parse_float(value: Option<String>) -> f64 {
    value
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn shift_from_row(row: &sqlx::mysql::MySqlRow) -> Result<ShiftRecord, ShiftError> {
    Ok(ShiftRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        staff_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(other)?
            .unwrap_or(0),
        department_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0),
        date: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        start_time: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        end_time: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        break_duration_minutes: row
            .try_get::<Option<i64>, _>(8)
            .map_err(other)?
            .unwrap_or(0) as i32,
        status: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        clock_in_at: row.try_get(10).map_err(other)?,
        clock_out_at: row.try_get(11).map_err(other)?,
        hours_worked: parse_float(row.try_get::<Option<String>, _>(12).map_err(other)?),
        overtime_hours: parse_float(row.try_get::<Option<String>, _>(13).map_err(other)?),
        notes: row
            .try_get::<Option<String>, _>(14)
            .map_err(other)?
            .unwrap_or_default(),
        location_id: row
            .try_get::<Option<i64>, _>(15)
            .map_err(other)?
            .unwrap_or(0),
        name: row
            .try_get::<Option<String>, _>(16)
            .map_err(other)?
            .unwrap_or_default(),
        color: row
            .try_get::<Option<String>, _>(17)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get(18).map_err(other)?,
        updated_at: row.try_get(19).map_err(other)?,
    })
}

fn assignment_from_row(row: &sqlx::mysql::MySqlRow) -> Result<ShiftAssignmentRecord, ShiftError> {
    Ok(ShiftAssignmentRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        shift_id: row.try_get(4).map_err(other)?,
        date: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        published: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get(8).map_err(other)?,
        updated_at: row.try_get(9).map_err(other)?,
    })
}

fn availability_from_row(row: &sqlx::mysql::MySqlRow) -> Result<AvailabilityRecord, ShiftError> {
    let day = row
        .try_get::<Option<i64>, _>(4)
        .map_err(other)?
        .map(|value| value as i32)
        .unwrap_or(NO_DAY_OF_WEEK);
    Ok(AvailabilityRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        staff_id: row.try_get(3).map_err(other)?,
        day_of_week: day,
        specific_date: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        start_time: trim_seconds(
            &row.try_get::<Option<String>, _>(6)
                .map_err(other)?
                .unwrap_or_default(),
        ),
        end_time: trim_seconds(
            &row.try_get::<Option<String>, _>(7)
                .map_err(other)?
                .unwrap_or_default(),
        ),
        is_available: row
            .try_get::<Option<i64>, _>(8)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get(9).map_err(other)?,
        updated_at: row.try_get(10).map_err(other)?,
    })
}

fn break_from_row(row: &sqlx::mysql::MySqlRow) -> Result<BreakRecord, ShiftError> {
    Ok(BreakRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        staff_id: row.try_get(4).map_err(other)?,
        staff_name: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        break_type: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        started_at: row.try_get(7).map_err(other)?,
        ended_at: row.try_get(8).map_err(other)?,
        duration_minutes: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .map(|value| value as i32),
        created_at: row.try_get(10).map_err(other)?,
        updated_at: row.try_get(11).map_err(other)?,
    })
}

fn is_duplicate(error: &sqlx::Error) -> bool {
    error.to_string().contains("Duplicate entry")
}

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl ShiftRepository for SqlxShiftRepository {
    async fn list_shifts(
        &self,
        business_id: i64,
        params: &ListShiftsParams,
    ) -> Result<(Vec<ShiftRecord>, i64), ShiftError> {
        let staff_filter = optional_id(params.staff_id);
        let date_filter = parse_optional_date(&params.date);
        let location_filter = optional_id(params.location_id);
        let kind_filter = optional_text(&params.kind);
        let query = format!(
            "SELECT {SHIFT_COLUMNS} FROM hr_shifts WHERE business_id = ? \
               AND (? IS NULL OR staff_id = ?) \
               AND (? IS NULL OR date = ?) \
               AND (? IS NULL OR location_id = ?) \
               AND (? IS NULL OR (? = 'template' AND staff_id IS NULL) \
                    OR (? = 'attendance' AND staff_id IS NOT NULL)) \
             ORDER BY date DESC, start_time ASC, name ASC, id ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(staff_filter)
            .bind(staff_filter)
            .bind(date_filter)
            .bind(date_filter)
            .bind(location_filter)
            .bind(location_filter)
            .bind(kind_filter)
            .bind(kind_filter)
            .bind(kind_filter)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(shift_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), params.limit, params.offset) {
            return Ok((items, total));
        }
        let count = sqlx::query(
            "SELECT COUNT(*) FROM hr_shifts WHERE business_id = ? \
               AND (? IS NULL OR staff_id = ?) \
               AND (? IS NULL OR date = ?) \
               AND (? IS NULL OR location_id = ?) \
               AND (? IS NULL OR (? = 'template' AND staff_id IS NULL) \
                    OR (? = 'attendance' AND staff_id IS NOT NULL))",
        )
        .bind(business_id)
        .bind(staff_filter)
        .bind(staff_filter)
        .bind(date_filter)
        .bind(date_filter)
        .bind(location_filter)
        .bind(location_filter)
        .bind(kind_filter)
        .bind(kind_filter)
        .bind(kind_filter)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn get_shift(&self, business_id: i64, id: i64) -> Result<ShiftRecord, ShiftError> {
        let query =
            format!("SELECT {SHIFT_COLUMNS} FROM hr_shifts WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => shift_from_row(&row),
            None => Err(ShiftError::ShiftNotFound),
        }
    }

    async fn create_shift(
        &self,
        business_id: i64,
        record: &ShiftRecord,
    ) -> Result<ShiftRecord, ShiftError> {
        let date = if record.date.is_empty() {
            None
        } else {
            parse_date_strict(&record.date)
        };
        let break_duration = if record.break_duration_minutes == 0 {
            None
        } else {
            Some(record.break_duration_minutes)
        };
        let result = sqlx::query(
            "INSERT INTO hr_shifts \
               (owner_id, business_id, staff_id, department_id, date, start_time, end_time, \
                break_duration_minutes, status, notes, location_id, name, color) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(optional_id(record.staff_id))
        .bind(optional_id(record.department_id))
        .bind(date)
        .bind(&record.start_time)
        .bind(&record.end_time)
        .bind(break_duration)
        .bind(optional_text(&record.status))
        .bind(optional_text(&record.notes))
        .bind(optional_id(record.location_id))
        .bind(optional_text(&record.name))
        .bind(optional_text(&record.color))
        .execute(&self.pool)
        .await
        .map_err(other)?;
        self.get_shift(business_id, result.last_insert_id() as i64)
            .await
    }

    async fn update_shift(&self, business_id: i64, record: &ShiftRecord) -> Result<(), ShiftError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let locked = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_shifts \
             WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(record.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(other)?;
        if locked.is_none() {
            let _ = tx.rollback().await;
            return Err(ShiftError::ShiftNotFound);
        }
        let date = if record.date.is_empty() {
            None
        } else {
            parse_date_strict(&record.date)
        };
        let break_duration = if record.break_duration_minutes == 0 {
            None
        } else {
            Some(record.break_duration_minutes)
        };
        sqlx::query(
            "UPDATE hr_shifts \
             SET staff_id = ?, department_id = ?, date = ?, start_time = ?, end_time = ?, \
                 break_duration_minutes = ?, status = ?, notes = ?, location_id = ?, \
                 name = ?, color = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(optional_id(record.staff_id))
        .bind(optional_id(record.department_id))
        .bind(date)
        .bind(&record.start_time)
        .bind(&record.end_time)
        .bind(break_duration)
        .bind(optional_text(&record.status))
        .bind(optional_text(&record.notes))
        .bind(optional_id(record.location_id))
        .bind(optional_text(&record.name))
        .bind(optional_text(&record.color))
        .bind(record.id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn delete_shift(&self, business_id: i64, id: i64) -> Result<(), ShiftError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let locked = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_shifts \
             WHERE business_id = ? AND id = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(other)?;
        if locked.is_none() {
            let _ = tx.rollback().await;
            return Err(ShiftError::ShiftNotFound);
        }
        sqlx::query("DELETE FROM hr_shifts WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn list_roster_assignments(
        &self,
        business_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<ShiftAssignmentRecord>, ShiftError> {
        let ws = parse_date_strict(week_start).ok_or(ShiftError::InvalidScheduleDate)?;
        let we = parse_date_strict(week_end).ok_or(ShiftError::InvalidScheduleDate)?;
        let query = format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM hr_shift_assignments \
             WHERE business_id = ? AND date >= ? AND date < ? \
             ORDER BY date ASC, employee_id ASC LIMIT 5000 OFFSET 0"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(ws)
            .bind(we)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(assignment_from_row(&row)?);
        }
        Ok(items)
    }

    async fn create_shift_assignment(
        &self,
        business_id: i64,
        assignment: &ShiftAssignmentRecord,
    ) -> Result<ShiftAssignmentRecord, ShiftError> {
        let date = parse_date_strict(&assignment.date)
            .ok_or_else(|| ShiftError::Other("invalid date".to_string()))?;
        let mut tx = onion_platform::database::begin_read_committed(&self.pool)
            .await
            .map_err(other)?;
        // A cancelled shift gives its day back.
        sqlx::query(
            "DELETE FROM hr_shift_assignments \
             WHERE business_id = ? AND employee_id = ? AND date = ? AND status = 'cancelled'",
        )
        .bind(business_id)
        .bind(assignment.employee_id)
        .bind(date)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        let result = sqlx::query(
            "INSERT INTO hr_shift_assignments \
               (owner_id, business_id, employee_id, shift_id, date, status) \
             VALUES (?, ?, ?, ?, ?, 'scheduled')",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(assignment.employee_id)
        .bind(assignment.shift_id)
        .bind(date)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if is_duplicate(&error) {
                ShiftError::RosterConflict
            } else {
                other(error)
            }
        })?;
        tx.commit().await.map_err(other)?;
        let id = result.last_insert_id() as i64;
        let query = format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM hr_shift_assignments \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => assignment_from_row(&row),
            None => Err(ShiftError::Other("assignment not found".to_string())),
        }
    }

    async fn publish_roster_assignments(
        &self,
        business_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<(), ShiftError> {
        let ws = parse_date_strict(week_start)
            .ok_or_else(|| ShiftError::Other("invalid week start".to_string()))?;
        let we = parse_date_strict(week_end)
            .ok_or_else(|| ShiftError::Other("invalid week end".to_string()))?;
        sqlx::query(
            "UPDATE hr_shift_assignments \
             SET published = TRUE, updated_at = NOW() \
             WHERE business_id = ? AND date >= ? AND date < ?",
        )
        .bind(business_id)
        .bind(ws)
        .bind(we)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn set_assignment_outcome(
        &self,
        business_id: i64,
        id: i64,
        status: &str,
        decided_by: i64,
    ) -> Result<ShiftAssignmentRecord, ShiftError> {
        sqlx::query(
            "UPDATE hr_shift_assignments SET status = ?, \
               outcome_source = IF(? = 'scheduled', NULL, 'manager'), \
               outcome_by = ?, outcome_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ?",
        )
        .bind(status)
        .bind(status)
        .bind(decided_by)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let query = format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM hr_shift_assignments \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?
            .ok_or(ShiftError::ShiftNotFound)?;
        assignment_from_row(&row)
    }

    async fn list_employee_assignments_for_date(
        &self,
        business_id: i64,
        employee_id: i64,
        date: &str,
    ) -> Result<Vec<ShiftAssignmentRecord>, ShiftError> {
        let day =
            parse_date_strict(date).ok_or_else(|| ShiftError::Other("invalid date".to_string()))?;
        let query = format!(
            "SELECT {ASSIGNMENT_COLUMNS} FROM hr_shift_assignments \
             WHERE business_id = ? AND employee_id = ? AND date = ? LIMIT 100 OFFSET 0"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .bind(day)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(assignment_from_row(&row)?);
        }
        Ok(items)
    }

    async fn list_staff_shifts_in_range(
        &self,
        business_id: i64,
        staff_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<ShiftRecord>, ShiftError> {
        let ws = parse_date_strict(week_start)
            .ok_or_else(|| ShiftError::Other("invalid week start".to_string()))?;
        let we = parse_date_strict(week_end)
            .ok_or_else(|| ShiftError::Other("invalid week end".to_string()))?;
        let query = format!(
            "SELECT {SHIFT_COLUMNS} FROM hr_shifts \
             WHERE business_id = ? AND staff_id = ? AND date >= ? AND date < ? \
             ORDER BY date ASC, start_time ASC, id ASC LIMIT 5000 OFFSET 0"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(staff_id)
            .bind(ws)
            .bind(we)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(shift_from_row(&row)?);
        }
        Ok(items)
    }

    async fn list_published_staff_assignments_in_range(
        &self,
        business_id: i64,
        staff_id: i64,
        week_start: &str,
        week_end: &str,
    ) -> Result<Vec<MyScheduleShift>, ShiftError> {
        let ws = parse_date_strict(week_start)
            .ok_or_else(|| ShiftError::Other("invalid week start".to_string()))?;
        let we = parse_date_strict(week_end)
            .ok_or_else(|| ShiftError::Other("invalid week end".to_string()))?;
        let rows = sqlx::query(
            "SELECT CAST(a.id AS SIGNED), CAST(a.date AS CHAR), a.status, \
                    CAST(a.published AS SIGNED), s.name, CAST(s.start_time AS CHAR), \
                    CAST(s.end_time AS CHAR), s.color \
             FROM hr_shift_assignments a \
             INNER JOIN hr_shifts s ON s.id = a.shift_id AND s.business_id = a.business_id \
             WHERE a.business_id = ? AND a.employee_id = ? AND a.published = TRUE \
               AND a.date >= ? AND a.date < ? \
             ORDER BY a.date ASC, s.start_time ASC, a.id ASC LIMIT 5000 OFFSET 0",
        )
        .bind(business_id)
        .bind(staff_id)
        .bind(ws)
        .bind(we)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(MyScheduleShift {
                id: row.try_get(0).map_err(other)?,
                source: "assignment".to_string(),
                date: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(other)?
                    .unwrap_or_default(),
                status: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(other)?
                    .unwrap_or_default(),
                published: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(other)?
                    .unwrap_or(0)
                    != 0,
                name: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(other)?
                    .unwrap_or_default(),
                start_time: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(other)?
                    .unwrap_or_default(),
                end_time: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(other)?
                    .unwrap_or_default(),
                color: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(other)?
                    .unwrap_or_default(),
                notes: String::new(),
            });
        }
        Ok(items)
    }

    async fn list_availability(
        &self,
        business_id: i64,
        params: &ListAvailabilityParams,
    ) -> Result<(Vec<AvailabilityRecord>, i64), ShiftError> {
        let staff_filter = optional_id(params.staff_id);
        let day_filter = params.day_of_week.map(i64::from);
        let date_from = parse_optional_date(&params.date_from);
        let date_to = parse_optional_date(&params.date_to);
        let query = format!(
            "SELECT {AVAILABILITY_COLUMNS} FROM hr_staff_availability WHERE business_id = ? \
               AND (? IS NULL OR staff_id = ?) \
               AND (? IS NULL OR day_of_week = ?) \
               AND (? IS NULL OR specific_date IS NULL OR specific_date >= ?) \
               AND (? IS NULL OR specific_date IS NULL OR specific_date <= ?) \
             ORDER BY staff_id ASC, day_of_week ASC, specific_date ASC, start_time ASC \
             LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(staff_filter)
            .bind(staff_filter)
            .bind(day_filter)
            .bind(day_filter)
            .bind(date_from)
            .bind(date_from)
            .bind(date_to)
            .bind(date_to)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(availability_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), params.limit, params.offset) {
            return Ok((items, total));
        }
        let count = sqlx::query(
            "SELECT COUNT(*) FROM hr_staff_availability WHERE business_id = ? \
               AND (? IS NULL OR staff_id = ?) \
               AND (? IS NULL OR day_of_week = ?) \
               AND (? IS NULL OR specific_date IS NULL OR specific_date >= ?) \
               AND (? IS NULL OR specific_date IS NULL OR specific_date <= ?)",
        )
        .bind(business_id)
        .bind(staff_filter)
        .bind(staff_filter)
        .bind(day_filter)
        .bind(day_filter)
        .bind(date_from)
        .bind(date_from)
        .bind(date_to)
        .bind(date_to)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn get_availability(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<AvailabilityRecord, ShiftError> {
        let query = format!(
            "SELECT {AVAILABILITY_COLUMNS} FROM hr_staff_availability \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => availability_from_row(&row),
            None => Err(ShiftError::AvailabilityNotFound),
        }
    }

    async fn upsert_availability(
        &self,
        business_id: i64,
        entry: &AvailabilityRecord,
    ) -> Result<AvailabilityRecord, ShiftError> {
        let day = if entry.day_of_week == NO_DAY_OF_WEEK {
            None
        } else {
            Some(i64::from(entry.day_of_week))
        };
        let specific_date = parse_optional_date(&entry.specific_date);
        let mut target_id = entry.id;
        if target_id == 0 {
            let existing = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_staff_availability \
                 WHERE business_id = ? AND staff_id = ? \
                   AND IFNULL(day_of_week, -1) = IFNULL(?, -1) \
                   AND IFNULL(specific_date, '1000-01-01') = IFNULL(?, '1000-01-01') \
                   AND start_time = ? LIMIT 1",
            )
            .bind(business_id)
            .bind(entry.staff_id)
            .bind(day)
            .bind(specific_date)
            .bind(&entry.start_time)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if let Some(row) = existing {
                target_id = row.try_get::<i64, _>(0).map_err(other)?;
            }
        }
        if target_id == 0 {
            let result = sqlx::query(
                "INSERT INTO hr_staff_availability \
                   (owner_id, business_id, staff_id, day_of_week, specific_date, \
                    start_time, end_time, is_available) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(entry.owner_id)
            .bind(business_id)
            .bind(entry.staff_id)
            .bind(day)
            .bind(specific_date)
            .bind(&entry.start_time)
            .bind(&entry.end_time)
            .bind(entry.is_available)
            .execute(&self.pool)
            .await
            .map_err(other)?;
            target_id = result.last_insert_id() as i64;
        } else {
            sqlx::query(
                "UPDATE hr_staff_availability \
                 SET day_of_week = ?, specific_date = ?, start_time = ?, end_time = ?, \
                     is_available = ?, updated_at = NOW() \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(day)
            .bind(specific_date)
            .bind(&entry.start_time)
            .bind(&entry.end_time)
            .bind(entry.is_available)
            .bind(business_id)
            .bind(target_id)
            .execute(&self.pool)
            .await
            .map_err(other)?;
        }
        self.get_availability(business_id, target_id).await
    }

    async fn delete_availability(&self, business_id: i64, id: i64) -> Result<(), ShiftError> {
        let result =
            sqlx::query("DELETE FROM hr_staff_availability WHERE business_id = ? AND id = ?")
                .bind(business_id)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(ShiftError::AvailabilityNotFound);
        }
        Ok(())
    }

    async fn list_availability_for_staff_date(
        &self,
        business_id: i64,
        staff_id: i64,
        date: &str,
        day_of_week: i32,
    ) -> Result<Vec<AvailabilityRecord>, ShiftError> {
        let query = format!(
            "SELECT {AVAILABILITY_COLUMNS} FROM hr_staff_availability \
             WHERE business_id = ? AND staff_id = ? \
               AND (specific_date = ? OR (specific_date IS NULL AND day_of_week = ?)) \
             ORDER BY specific_date IS NULL ASC, start_time ASC LIMIT 100 OFFSET 0"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(staff_id)
            .bind(parse_optional_date(date))
            .bind(i64::from(day_of_week))
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(availability_from_row(&row)?);
        }
        Ok(items)
    }

    async fn list_breaks(
        &self,
        business_id: i64,
        params: &ListBreaksParams,
    ) -> Result<Vec<BreakRecord>, ShiftError> {
        let employee_filter = params.employee_id.filter(|value| *value > 0);
        let query = format!(
            "SELECT {BREAK_COLUMNS} FROM hr_breaks \
             WHERE business_id = ? AND (? IS NULL OR employee_id = ?) \
             ORDER BY started_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_filter)
            .bind(employee_filter)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(break_from_row(&row)?);
        }
        Ok(items)
    }

    async fn get_break(&self, business_id: i64, id: i64) -> Result<BreakRecord, ShiftError> {
        let query =
            format!("SELECT {BREAK_COLUMNS} FROM hr_breaks WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => break_from_row(&row),
            None => Err(ShiftError::BreakNotFound),
        }
    }

    async fn get_open_break_by_employee(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<Option<BreakRecord>, ShiftError> {
        let query = format!(
            "SELECT {BREAK_COLUMNS} FROM hr_breaks \
             WHERE business_id = ? AND employee_id = ? AND ended_at IS NULL \
             ORDER BY started_at DESC, id DESC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => Ok(Some(break_from_row(&row)?)),
            None => Ok(None),
        }
    }

    async fn has_open_attendance(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<bool, ShiftError> {
        let open: i64 = sqlx::query_scalar(
            "SELECT CAST(EXISTS(SELECT 1 FROM hr_attendance_records \
             WHERE business_id = ? AND employee_id = ? AND clock_out_at IS NULL) AS SIGNED)",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        Ok(open != 0)
    }

    async fn create_break(
        &self,
        business_id: i64,
        input: &StartBreakInput,
    ) -> Result<BreakRecord, ShiftError> {
        // Lock the open shift first, in the order clock out takes (shift, then
        // breaks): a break cannot start while that shift is being clocked out,
        // so clock out never misses it and leaves it open. The checks the
        // service ran before are repeated under the lock.
        let mut tx = self.pool.begin().await.map_err(other)?;
        let shift: Option<i64> = sqlx::query_scalar(
            "SELECT CAST(id AS SIGNED) FROM hr_attendance_records \
             WHERE business_id = ? AND employee_id = ? AND clock_out_at IS NULL \
             ORDER BY clock_in_at DESC LIMIT 1 FOR UPDATE",
        )
        .bind(business_id)
        .bind(input.employee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(other)?;
        if shift.is_none() {
            return Err(ShiftError::NotClockedIn);
        }
        let open: i64 = sqlx::query_scalar(
            "SELECT CAST(EXISTS(SELECT 1 FROM hr_breaks \
             WHERE business_id = ? AND employee_id = ? AND ended_at IS NULL) AS SIGNED)",
        )
        .bind(business_id)
        .bind(input.employee_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(other)?;
        if open != 0 {
            return Err(ShiftError::BreakAlreadyOpen);
        }
        let result = sqlx::query(
            "INSERT INTO hr_breaks \
               (owner_id, business_id, employee_id, staff_id, staff_name, break_type, started_at) \
             VALUES (?, ?, ?, ?, ?, ?, NOW())",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(input.employee_id)
        .bind(input.staff_id)
        .bind(&input.staff_name)
        .bind(&input.break_type)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        tx.commit().await.map_err(other)?;
        self.get_break(business_id, result.last_insert_id() as i64)
            .await
    }

    async fn end_break(&self, business_id: i64, id: i64) -> Result<BreakRecord, ShiftError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let open: Option<(i64, i64, NaiveDateTime)> = sqlx::query_as(
            "SELECT CAST(employee_id AS SIGNED), CAST(staff_id AS SIGNED), \
                    CAST(started_at AS DATETIME) \
             FROM hr_breaks WHERE business_id = ? AND id = ? AND ended_at IS NULL FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(other)?;
        let Some((employee_id, staff_id, started_at)) = open else {
            drop(tx);
            let existing = self.get_break(business_id, id).await?;
            if existing.ended_at.is_some() {
                return Err(ShiftError::BreakAlreadyEnded);
            }
            return Err(ShiftError::BreakNotFound);
        };
        // Breaks from before #2057 carry only a staff row.
        let employee_id = if employee_id > 0 {
            employee_id
        } else if staff_id > 0 {
            self.employee_id_by_staff_id(business_id, staff_id).await?
        } else {
            0
        };
        // A break ends no later than the shift it was taken in. A break whose
        // shift was already clocked out ends at that clock out, so one left open
        // for days does not get recorded as days (T-1238). A break in the shift
        // still open ends now, as before. A break in no shift at all ends at its
        // start. The closed shift is checked first: a T-1322 shift left open from
        // an earlier day must not pull an older break up to now. Attendance is
        // read without a lock, as clock out locks attendance before breaks.
        let ends_at: NaiveDateTime = sqlx::query_scalar(
            "SELECT CAST(COALESCE( \
               (SELECT MIN(clock_out_at) FROM hr_attendance_records \
                WHERE business_id = ? AND employee_id = ? AND ? > 0 \
                  AND clock_out_at IS NOT NULL AND clock_out_at >= ? \
                  AND clock_in_at <= ? + INTERVAL 1 SECOND), \
               (SELECT NOW() FROM hr_attendance_records \
                WHERE business_id = ? AND employee_id = ? AND ? > 0 \
                  AND clock_out_at IS NULL AND clock_in_at <= ? + INTERVAL 1 SECOND LIMIT 1), \
               ?) AS DATETIME)",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(started_at)
        .bind(started_at)
        .bind(business_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(started_at)
        .bind(started_at)
        .fetch_one(&mut *tx)
        .await
        .map_err(other)?;
        sqlx::query(
            "UPDATE hr_breaks \
             SET ended_at = GREATEST(started_at, ?), \
                 duration_minutes = GREATEST(0, TIMESTAMPDIFF(MINUTE, started_at, ?)), \
                 updated_at = NOW() \
             WHERE business_id = ? AND id = ? AND ended_at IS NULL",
        )
        .bind(ends_at)
        .bind(ends_at)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        tx.commit().await.map_err(other)?;
        self.get_break(business_id, id).await
    }

    async fn staff_id_by_user_id(&self, business_id: i64, user_id: i64) -> Result<i64, ShiftError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_staff \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(ShiftError::StaffNotLinked);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn staff_id_by_employee_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, ShiftError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_staff \
             WHERE business_id = ? AND employee_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(ShiftError::StaffNotLinked);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, ShiftError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(ShiftError::Other("employee not found".to_string()));
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn employee_id_by_staff_id(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<i64, ShiftError> {
        let employee: Option<Option<i64>> = sqlx::query_scalar(
            "SELECT CAST(COALESCE(s.employee_id, e.id) AS SIGNED) FROM hr_staff s \
             LEFT JOIN hr_employees e ON e.business_id = s.business_id AND e.user_id = s.user_id \
             WHERE s.business_id = ? AND s.id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(staff_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        Ok(employee.flatten().unwrap_or(0))
    }

    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, ShiftError> {
        let rows = sqlx::query(
            "SELECT CAST(r.permissions AS CHAR) FROM hr_roles r \
             JOIN hr_employee_roles er ON er.role_id = r.id AND er.business_id = r.business_id \
             WHERE er.business_id = ? AND er.employee_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        for row in rows {
            let raw = row
                .try_get::<Option<String>, _>(0)
                .map_err(other)?
                .unwrap_or_default();
            if let Ok(permissions) = serde_json::from_str::<HashMap<String, bool>>(&raw) {
                if permissions.get(permission_key).copied().unwrap_or(false) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    async fn employee_display_name(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<String, ShiftError> {
        let row = sqlx::query(
            "SELECT COALESCE(first_name, ''), COALESCE(last_name, ''), COALESCE(email, '') \
             FROM hr_employees WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(String::new());
        };
        let first = row.try_get::<String, _>(0).map_err(other)?;
        let last = row.try_get::<String, _>(1).map_err(other)?;
        let email = row.try_get::<String, _>(2).map_err(other)?;
        let name = format!("{} {}", first, last).trim().to_string();
        if name.is_empty() {
            Ok(email.trim().to_string())
        } else {
            Ok(name)
        }
    }

    async fn has_approved_leave(
        &self,
        business_id: i64,
        staff_id: i64,
        date: &str,
    ) -> Result<bool, ShiftError> {
        let Some(day) = parse_date_strict(date) else {
            return Ok(false);
        };
        let row = sqlx::query(
            "SELECT 1 FROM hr_staff s \
             LEFT JOIN hr_employees e ON e.business_id = s.business_id AND e.user_id = s.user_id \
             JOIN hr_leave_requests l ON l.business_id = s.business_id \
               AND l.employee_id = COALESCE(NULLIF(s.employee_id, 0), e.id) \
             WHERE s.business_id = ? AND s.id = ? AND l.status = 'approved' \
               AND l.start_date <= ? AND l.end_date >= ? LIMIT 1",
        )
        .bind(business_id)
        .bind(staff_id)
        .bind(day)
        .bind(day)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        Ok(row.is_some())
    }
}
