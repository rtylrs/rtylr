use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use sqlx::mysql::MySqlPool;
use sqlx::{QueryBuilder, Row};

use crate::application::TimeRepository;
use crate::domain::{
    parse_date_strict, ApprovalChainInfo, ApprovalLevelInfo, ListTimeEntriesParams,
    ListTimesheetsParams, TimeEntryRecord, TimeError, TimesheetRecord,
};

const TIME_ENTRY_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(timesheet_id AS SIGNED), \
    CAST(project_id AS SIGNED), CAST(task_id AS SIGNED), CAST(category_id AS SIGNED), \
    CAST(date AS CHAR), CAST(duration_minutes AS SIGNED), start_time, end_time, description, \
    CAST(is_billable AS SIGNED), status, rejection_reason, CAST(approved_by AS SIGNED), \
    source, CAST(billable_invoice_id AS SIGNED), \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

const TIMESHEET_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), CAST(period_start AS CHAR), \
    CAST(period_end AS CHAR), status, CAST(current_approval_level AS SIGNED), \
    CAST(submitted_at AS DATETIME), CAST(total_minutes AS SIGNED), rejection_reason, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxTimeRepository {
    pool: MySqlPool,
}

impl SqlxTimeRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> TimeError {
    TimeError::Other(error.to_string())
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

fn parse_optional_filter_date(value: &Option<String>) -> Result<Option<NaiveDate>, TimeError> {
    match value {
        None => Ok(None),
        Some(text) if text.is_empty() => Ok(None),
        Some(text) => parse_date_strict(text)
            .map(Some)
            .ok_or_else(|| TimeError::Other(format!("invalid date {text:?}"))),
    }
}

/// The last page already tells how many rows there are, so it needs no count query.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

fn time_entry_from_row(row: &sqlx::mysql::MySqlRow) -> Result<TimeEntryRecord, TimeError> {
    Ok(TimeEntryRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        timesheet_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0),
        project_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0),
        task_id: row
            .try_get::<Option<i64>, _>(6)
            .map_err(other)?
            .unwrap_or(0),
        category_id: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0),
        date: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        duration_minutes: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .unwrap_or(0) as i32,
        start_time: row
            .try_get::<Option<String>, _>(10)
            .map_err(other)?
            .unwrap_or_default(),
        end_time: row
            .try_get::<Option<String>, _>(11)
            .map_err(other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(12)
            .map_err(other)?
            .unwrap_or_default(),
        is_billable: row
            .try_get::<Option<i64>, _>(13)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        status: row
            .try_get::<Option<String>, _>(14)
            .map_err(other)?
            .unwrap_or_default(),
        rejection_reason: row
            .try_get::<Option<String>, _>(15)
            .map_err(other)?
            .unwrap_or_default(),
        approved_by: row
            .try_get::<Option<i64>, _>(16)
            .map_err(other)?
            .unwrap_or(0),
        source: row
            .try_get::<Option<String>, _>(17)
            .map_err(other)?
            .unwrap_or_default(),
        billable_invoice_id: row
            .try_get::<Option<i64>, _>(18)
            .map_err(other)?
            .unwrap_or(0),
        created_at: row.try_get(19).map_err(other)?,
        updated_at: row.try_get(20).map_err(other)?,
    })
}

fn timesheet_from_row(row: &sqlx::mysql::MySqlRow) -> Result<TimesheetRecord, TimeError> {
    Ok(TimesheetRecord {
        id: row.try_get(0).map_err(other)?,
        owner_id: row.try_get(1).map_err(other)?,
        business_id: row.try_get(2).map_err(other)?,
        employee_id: row.try_get(3).map_err(other)?,
        period_start: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        period_end: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        current_approval_level: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0) as i32,
        submitted_at: row.try_get(8).map_err(other)?,
        total_minutes: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .unwrap_or(0) as i32,
        rejection_reason: row
            .try_get::<Option<String>, _>(10)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get(11).map_err(other)?,
        updated_at: row.try_get(12).map_err(other)?,
    })
}

#[async_trait]
impl TimeRepository for SqlxTimeRepository {
    async fn list_time_entries(
        &self,
        business_id: i64,
        params: &ListTimeEntriesParams,
    ) -> Result<(Vec<TimeEntryRecord>, i64), TimeError> {
        let from_date = parse_optional_filter_date(&params.from_date)?;
        let to_date = parse_optional_filter_date(&params.to_date)?;
        let query = format!(
            "SELECT {TIME_ENTRY_COLUMNS} FROM hr_time_entries WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR date >= ?) \
               AND (? IS NULL OR date <= ?) \
               AND (? IS NULL OR project_id = ?) \
               AND (? IS NULL OR is_billable = ?) \
               AND (? IS NULL OR status = ?) \
             ORDER BY date DESC, created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .bind(from_date)
            .bind(from_date)
            .bind(to_date)
            .bind(to_date)
            .bind(params.project_id)
            .bind(params.project_id)
            .bind(params.is_billable)
            .bind(params.is_billable)
            .bind(params.status.as_deref())
            .bind(params.status.as_deref())
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(time_entry_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), params.limit, params.offset) {
            return Ok((items, total));
        }
        let count = sqlx::query(
            "SELECT COUNT(*) FROM hr_time_entries WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR date >= ?) \
               AND (? IS NULL OR date <= ?) \
               AND (? IS NULL OR project_id = ?) \
               AND (? IS NULL OR is_billable = ?) \
               AND (? IS NULL OR status = ?)",
        )
        .bind(business_id)
        .bind(params.employee_id)
        .bind(params.employee_id)
        .bind(from_date)
        .bind(from_date)
        .bind(to_date)
        .bind(to_date)
        .bind(params.project_id)
        .bind(params.project_id)
        .bind(params.is_billable)
        .bind(params.is_billable)
        .bind(params.status.as_deref())
        .bind(params.status.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn list_time_entries_in_periods(
        &self,
        business_id: i64,
        timesheets: &[TimesheetRecord],
    ) -> Result<Vec<TimeEntryRecord>, TimeError> {
        if timesheets.is_empty() {
            return Ok(Vec::new());
        }
        let mut query = QueryBuilder::new(format!(
            "SELECT {TIME_ENTRY_COLUMNS} FROM hr_time_entries WHERE business_id = "
        ));
        query.push_bind(business_id).push(" AND (");
        for (index, timesheet) in timesheets.iter().enumerate() {
            let start = parse_date_strict(&timesheet.period_start)
                .ok_or_else(|| TimeError::Other("invalid period_start".to_string()))?;
            let end = parse_date_strict(&timesheet.period_end)
                .ok_or_else(|| TimeError::Other("invalid period_end".to_string()))?;
            if index > 0 {
                query.push(" OR ");
            }
            query
                .push("(employee_id = ")
                .push_bind(timesheet.employee_id)
                .push(" AND date BETWEEN ")
                .push_bind(start)
                .push(" AND ")
                .push_bind(end)
                .push(")");
        }
        query.push(") ORDER BY date DESC, created_at DESC, id DESC");
        let rows = query.build().fetch_all(&self.pool).await.map_err(other)?;
        rows.iter().map(time_entry_from_row).collect()
    }

    async fn get_time_entry(
        &self,
        business_id: i64,
        entry_id: i64,
    ) -> Result<TimeEntryRecord, TimeError> {
        let query = format!(
            "SELECT {TIME_ENTRY_COLUMNS} FROM hr_time_entries \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(entry_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => time_entry_from_row(&row),
            None => Err(TimeError::TimeEntryNotFound),
        }
    }

    async fn create_time_entry(
        &self,
        business_id: i64,
        entry: &TimeEntryRecord,
    ) -> Result<TimeEntryRecord, TimeError> {
        let date = parse_date_strict(&entry.date)
            .ok_or_else(|| TimeError::Other("invalid date".to_string()))?;
        let result = sqlx::query(
            "INSERT INTO hr_time_entries \
               (owner_id, business_id, employee_id, timesheet_id, project_id, task_id, category_id, \
                date, duration_minutes, start_time, end_time, description, is_billable, \
                status, rejection_reason, approved_by, source) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(entry.employee_id)
        .bind(optional_id(entry.timesheet_id))
        .bind(optional_id(entry.project_id))
        .bind(optional_id(entry.task_id))
        .bind(optional_id(entry.category_id))
        .bind(date)
        .bind(entry.duration_minutes)
        .bind(optional_text(&entry.start_time))
        .bind(optional_text(&entry.end_time))
        .bind(optional_text(&entry.description))
        .bind(entry.is_billable)
        .bind(&entry.status)
        .bind(optional_text(&entry.rejection_reason))
        .bind(optional_id(entry.approved_by))
        .bind(&entry.source)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = entry.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn update_time_entry(
        &self,
        business_id: i64,
        entry: &TimeEntryRecord,
    ) -> Result<TimeEntryRecord, TimeError> {
        let date = parse_date_strict(&entry.date)
            .ok_or_else(|| TimeError::Other("invalid date".to_string()))?;
        sqlx::query(
            "UPDATE hr_time_entries \
             SET employee_id = ?, timesheet_id = ?, project_id = ?, task_id = ?, category_id = ?, \
                 date = ?, duration_minutes = ?, start_time = ?, end_time = ?, description = ?, \
                 is_billable = ?, status = ?, rejection_reason = ?, approved_by = ?, source = ?, \
                 updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(entry.employee_id)
        .bind(optional_id(entry.timesheet_id))
        .bind(optional_id(entry.project_id))
        .bind(optional_id(entry.task_id))
        .bind(optional_id(entry.category_id))
        .bind(date)
        .bind(entry.duration_minutes)
        .bind(optional_text(&entry.start_time))
        .bind(optional_text(&entry.end_time))
        .bind(optional_text(&entry.description))
        .bind(entry.is_billable)
        .bind(&entry.status)
        .bind(optional_text(&entry.rejection_reason))
        .bind(optional_id(entry.approved_by))
        .bind(&entry.source)
        .bind(entry.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut updated = entry.clone();
        updated.business_id = business_id;
        Ok(updated)
    }

    async fn delete_time_entry(&self, business_id: i64, entry_id: i64) -> Result<(), TimeError> {
        sqlx::query("DELETE FROM hr_time_entries WHERE id = ? AND business_id = ?")
            .bind(entry_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(other)?;
        Ok(())
    }

    async fn get_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let query = format!(
            "SELECT {TIMESHEET_COLUMNS} FROM hr_timesheets \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(timesheet_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => timesheet_from_row(&row),
            None => Err(TimeError::TimesheetNotFound),
        }
    }

    async fn get_timesheet_for_period(
        &self,
        business_id: i64,
        employee_id: i64,
        period_start: &str,
    ) -> Result<Option<TimesheetRecord>, TimeError> {
        let start = parse_date_strict(period_start)
            .ok_or_else(|| TimeError::Other("invalid period_start".to_string()))?;
        let query = format!(
            "SELECT {TIMESHEET_COLUMNS} FROM hr_timesheets \
             WHERE business_id = ? AND employee_id = ? AND period_start = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .bind(start)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        row.as_ref().map(timesheet_from_row).transpose()
    }

    async fn create_timesheet(
        &self,
        business_id: i64,
        timesheet: &TimesheetRecord,
    ) -> Result<TimesheetRecord, TimeError> {
        let start = parse_date_strict(&timesheet.period_start)
            .ok_or_else(|| TimeError::Other("invalid period_start".to_string()))?;
        let end = parse_date_strict(&timesheet.period_end)
            .ok_or_else(|| TimeError::Other("invalid period_end".to_string()))?;
        let result = sqlx::query(
            "INSERT INTO hr_timesheets \
               (owner_id, business_id, employee_id, period_start, period_end, status, \
                current_approval_level, total_minutes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(timesheet.employee_id)
        .bind(start)
        .bind(end)
        .bind(&timesheet.status)
        .bind(timesheet.current_approval_level)
        .bind(timesheet.total_minutes)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = timesheet.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.submitted_at = None;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn list_timesheets(
        &self,
        business_id: i64,
        params: &ListTimesheetsParams,
    ) -> Result<(Vec<TimesheetRecord>, i64), TimeError> {
        let query = format!(
            "SELECT {TIMESHEET_COLUMNS} FROM hr_timesheets WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR status = ?) \
             ORDER BY period_start DESC, period_end DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(params.employee_id)
            .bind(params.employee_id)
            .bind(params.status.as_deref())
            .bind(params.status.as_deref())
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(timesheet_from_row(&row)?);
        }
        if let Some(total) = total_from_page(items.len(), params.limit, params.offset) {
            return Ok((items, total));
        }
        let count = sqlx::query(
            "SELECT COUNT(*) FROM hr_timesheets WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR status = ?)",
        )
        .bind(business_id)
        .bind(params.employee_id)
        .bind(params.employee_id)
        .bind(params.status.as_deref())
        .bind(params.status.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count.try_get::<i64, _>(0).map_err(other)?;
        Ok((items, total))
    }

    async fn submit_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), TimeError> = async {
            let result = sqlx::query(
                "UPDATE hr_timesheets \
                 SET status = 'submitted', submitted_at = NOW(), \
                     current_approval_level = 1, updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status IN ('draft', 'rejected')",
            )
            .bind(timesheet_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(TimeError::TimesheetAlreadySubmitted);
            }
            sqlx::query(
                "INSERT INTO hr_timesheet_approval_actions \
                   (owner_id, business_id, timesheet_id, approver_id, action, level, comment) \
                 VALUES (?, ?, ?, 0, 'submitted', 0, NULL)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(timesheet_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => {
                tx.commit().await.map_err(other)?;
                self.get_timesheet(business_id, timesheet_id).await
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn advance_approval_level(
        &self,
        business_id: i64,
        timesheet_id: i64,
        expected_level: i32,
        approver_id: i64,
    ) -> Result<TimesheetRecord, TimeError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), TimeError> = async {
            let result = sqlx::query(
                "UPDATE hr_timesheets \
                 SET current_approval_level = current_approval_level + 1, updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status = 'submitted' \
                   AND current_approval_level = ?",
            )
            .bind(timesheet_id)
            .bind(business_id)
            .bind(expected_level)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(TimeError::TimesheetNotPending);
            }
            sqlx::query(
                "INSERT INTO hr_timesheet_approval_actions \
                   (owner_id, business_id, timesheet_id, approver_id, action, level, comment) \
                 VALUES (?, ?, ?, ?, 'approved', ?, NULL)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(timesheet_id)
            .bind(approver_id)
            .bind(expected_level)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => {
                tx.commit().await.map_err(other)?;
                self.get_timesheet(business_id, timesheet_id).await
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn lock_timesheet_with_approval_action(
        &self,
        business_id: i64,
        timesheet_id: i64,
        approver_id: i64,
        level: i32,
    ) -> Result<TimesheetRecord, TimeError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), TimeError> = async {
            let result = sqlx::query(
                "UPDATE hr_timesheets SET status = 'locked', updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status = 'submitted'",
            )
            .bind(timesheet_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(TimeError::TimesheetNotPending);
            }
            let query = format!(
                "SELECT {TIMESHEET_COLUMNS} FROM hr_timesheets \
                 WHERE id = ? AND business_id = ?"
            );
            let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(timesheet_id)
                .bind(business_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(other)?;
            let Some(row) = row else {
                return Err(TimeError::TimesheetNotFound);
            };
            let timesheet = timesheet_from_row(&row)?;
            let period_start = parse_date_strict(&timesheet.period_start)
                .ok_or_else(|| TimeError::Other("invalid period_start".to_string()))?;
            let period_end = parse_date_strict(&timesheet.period_end)
                .ok_or_else(|| TimeError::Other("invalid period_end".to_string()))?;
            sqlx::query(
                "UPDATE hr_time_entries \
                 SET timesheet_id = COALESCE(timesheet_id, ?), \
                     status = 'approved', approved_by = ?, rejection_reason = NULL, \
                     updated_at = NOW() \
                 WHERE business_id = ? AND employee_id = ? \
                   AND (timesheet_id = ? OR (timesheet_id IS NULL AND date >= ? AND date <= ?)) \
                   AND status IN ('draft', 'rejected')",
            )
            .bind(timesheet_id)
            .bind(optional_id(approver_id))
            .bind(business_id)
            .bind(timesheet.employee_id)
            .bind(timesheet_id)
            .bind(period_start)
            .bind(period_end)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            sqlx::query(
                "INSERT INTO hr_timesheet_approval_actions \
                   (owner_id, business_id, timesheet_id, approver_id, action, level, comment) \
                 VALUES (?, ?, ?, ?, 'final_approved', ?, NULL)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(timesheet_id)
            .bind(approver_id)
            .bind(level)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => {
                tx.commit().await.map_err(other)?;
                self.get_timesheet(business_id, timesheet_id).await
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn reject_timesheet(
        &self,
        business_id: i64,
        timesheet_id: i64,
        reason: &str,
    ) -> Result<TimesheetRecord, TimeError> {
        let result = sqlx::query(
            "UPDATE hr_timesheets \
             SET status = 'rejected', rejection_reason = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'submitted'",
        )
        .bind(optional_text(reason))
        .bind(timesheet_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(TimeError::TimesheetNotPending);
        }
        self.get_timesheet(business_id, timesheet_id).await
    }

    async fn mark_entries_invoiced(
        &self,
        business_id: i64,
        invoice_id: i64,
        entry_ids: &[i64],
    ) -> Result<i64, TimeError> {
        if entry_ids.is_empty() {
            return Ok(0);
        }
        let mut query = QueryBuilder::new("UPDATE hr_time_entries SET billable_invoice_id = ");
        query
            .push_bind(invoice_id)
            .push(", updated_at = NOW() WHERE business_id = ")
            .push_bind(business_id)
            .push(
                " AND is_billable = TRUE AND status = 'approved' \
                 AND billable_invoice_id IS NULL AND id IN (",
            );
        let mut ids = query.separated(", ");
        for entry_id in entry_ids {
            ids.push_bind(*entry_id);
        }
        query.push(")");
        let result = query.build().execute(&self.pool).await.map_err(other)?;
        Ok(result.rows_affected() as i64)
    }

    async fn employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, TimeError> {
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
            return Err(TimeError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn employee_business_id(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<i64, TimeError> {
        let row = sqlx::query(
            "SELECT CAST(business_id AS SIGNED) FROM hr_employees \
             WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(employee_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(TimeError::EmployeeNotFound);
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, TimeError> {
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

    async fn has_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, TimeError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM hr_employee_roles \
             WHERE business_id = ? AND employee_id = ? AND role_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(role_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        Ok(row.try_get::<i64, _>(0).map_err(other)? > 0)
    }

    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, TimeError> {
        let chain_row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_approval_chains \
             WHERE business_id = ? AND request_type = ? LIMIT 1",
        )
        .bind(business_id)
        .bind(request_type)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(chain_row) = chain_row else {
            return Ok(None);
        };
        let chain_id = chain_row.try_get::<i64, _>(0).map_err(other)?;
        let rows = sqlx::query(
            "SELECT CAST(level_order AS SIGNED), approver_type, \
                    CAST(approver_role_id AS SIGNED), CAST(approver_employee_id AS SIGNED) \
             FROM hr_approval_chain_levels \
             WHERE business_id = ? AND approval_chain_id = ? \
             ORDER BY level_order ASC",
        )
        .bind(business_id)
        .bind(chain_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut levels = Vec::with_capacity(rows.len());
        for row in rows {
            levels.push(ApprovalLevelInfo {
                level_order: row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(other)?
                    .unwrap_or(0) as i32,
                approver_type: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(other)?
                    .unwrap_or_default(),
                approver_role_id: row
                    .try_get::<Option<i64>, _>(2)
                    .map_err(other)?
                    .unwrap_or(0),
                approver_employee_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(other)?
                    .unwrap_or(0),
            });
        }
        Ok(Some(ApprovalChainInfo {
            total_levels: levels.len() as i32,
            levels,
        }))
    }

    async fn list_timesheet_business_ids(&self) -> Result<Vec<i64>, TimeError> {
        let rows = sqlx::query(
            "SELECT DISTINCT CAST(business_id AS SIGNED) AS business_id FROM hr_time_entries \
             UNION \
             SELECT DISTINCT CAST(business_id AS SIGNED) AS business_id FROM hr_timesheets \
             ORDER BY business_id ASC LIMIT 500",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get::<i64, _>(0).map_err(other)?);
        }
        Ok(ids)
    }

    async fn list_unsubmitted_employees(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<i64>, TimeError> {
        let start = parse_date_strict(period_start)
            .ok_or_else(|| TimeError::Other("invalid period_start".to_string()))?;
        let end = parse_date_strict(period_end)
            .ok_or_else(|| TimeError::Other("invalid period_end".to_string()))?;
        let rows = sqlx::query(
            "SELECT DISTINCT e.employee_id \
             FROM hr_time_entries e \
             LEFT JOIN hr_timesheets t ON t.business_id = e.business_id \
               AND t.employee_id = e.employee_id \
               AND t.period_start = ? \
             WHERE e.business_id = ? \
               AND e.date >= ? AND e.date <= ? \
               AND (t.id IS NULL OR t.status = 'draft') \
             ORDER BY e.employee_id ASC LIMIT 500",
        )
        .bind(start)
        .bind(business_id)
        .bind(start)
        .bind(end)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get::<i64, _>(0).map_err(other)?);
        }
        Ok(ids)
    }
}
