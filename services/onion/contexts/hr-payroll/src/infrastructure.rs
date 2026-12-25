use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::{FinanceJournalPoster, PayrollRepository};
use crate::domain::{
    EmployeePayInfo, LegacyPayrollRecord, OvertimeSummary, PayrollConfigRecord, PayrollEntryRecord,
    PayrollError, PayrollJournalEntry, PayrollRecordInput, PayrollRunRecord, ShiftSummary,
    StaffPayRates, TimesheetSummary,
};

const INSERT_CHUNK_ROWS: usize = 500;

#[derive(Clone)]
pub struct SqlxPayrollRepository {
    pool: MySqlPool,
}

impl SqlxPayrollRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> PayrollError {
    PayrollError::Other(error.to_string())
}

fn decimal_to_cents(raw: &str) -> i64 {
    let text = raw.trim();
    if text.is_empty() {
        return 0;
    }
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = match body.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (body, ""),
    };
    let whole_value = if whole.is_empty() {
        0
    } else {
        whole.parse::<i64>().unwrap_or(0)
    };
    let mut padded: String = fraction.chars().take(2).collect();
    while padded.len() < 2 {
        padded.push('0');
    }
    let fraction_value = padded.parse::<i64>().unwrap_or(0);
    let total = whole_value
        .saturating_mul(100)
        .saturating_add(fraction_value);
    if negative {
        -total
    } else {
        total
    }
}

fn decimal_to_cents_opt(raw: Option<String>) -> i64 {
    raw.map(|value| decimal_to_cents(&value)).unwrap_or(0)
}

fn parse_f64(raw: Option<String>) -> f64 {
    raw.and_then(|value| value.trim().parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn cents_decimal(cents: i64) -> String {
    let negative = cents < 0;
    let absolute = cents.unsigned_abs();
    let value = format!("{}.{:02}", absolute / 100, absolute % 100);
    if negative {
        format!("-{value}")
    } else {
        value
    }
}

fn parse_optional_date(raw: Option<String>) -> Option<NaiveDate> {
    let text = raw?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

fn parse_optional_datetime(raw: Option<NaiveDateTime>) -> Option<NaiveDateTime> {
    raw
}

fn is_duplicate_key(error: &sqlx::Error) -> bool {
    if let Some(database) = error.as_database_error() {
        if database.is_unique_violation() {
            return true;
        }
        if database.code().as_deref() == Some("23000") || database.code().as_deref() == Some("1062")
        {
            return true;
        }
    }
    error.to_string().contains("Duplicate entry")
}

fn config_from_row(row: &MySqlRow) -> Result<PayrollConfigRecord, PayrollError> {
    Ok(PayrollConfigRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row
            .try_get::<Option<i64>, _>(1)
            .map_err(other)?
            .unwrap_or(0),
        business_id: row
            .try_get::<Option<i64>, _>(2)
            .map_err(other)?
            .unwrap_or(0),
        period_type: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        pay_day_of_month: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0) as i32,
        overtime_enabled: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(6).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
    })
}

const RUN_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(period_start AS CHAR), CAST(period_end AS CHAR), \
    status, CAST(created_by AS SIGNED), CAST(approved_by AS SIGNED), CAST(exported_at AS DATETIME), \
    CAST(total_gross AS CHAR), CAST(total_net AS CHAR), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

fn run_from_row(row: &MySqlRow) -> Result<PayrollRunRecord, PayrollError> {
    Ok(PayrollRunRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row
            .try_get::<Option<i64>, _>(1)
            .map_err(other)?
            .unwrap_or(0),
        business_id: row
            .try_get::<Option<i64>, _>(2)
            .map_err(other)?
            .unwrap_or(0),
        period_start: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        period_end: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        created_by: row
            .try_get::<Option<i64>, _>(6)
            .map_err(other)?
            .unwrap_or(0),
        approved_by: row
            .try_get::<Option<i64>, _>(7)
            .map_err(other)?
            .unwrap_or(0),
        exported_at: row.try_get::<Option<NaiveDateTime>, _>(8).map_err(other)?,
        total_gross_cents: decimal_to_cents_opt(
            row.try_get::<Option<String>, _>(9).map_err(other)?,
        ),
        total_net_cents: decimal_to_cents_opt(row.try_get::<Option<String>, _>(10).map_err(other)?),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(11).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
    })
}

const ENTRY_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(payroll_run_id AS SIGNED), CAST(employee_id AS SIGNED), \
    CAST(hours_worked AS DOUBLE), CAST(overtime_hours AS DOUBLE), \
    CAST(base_pay AS CHAR), CAST(overtime_pay AS CHAR), CAST(bonuses AS CHAR), \
    CAST(deductions AS CHAR), CAST(net_pay AS CHAR), CAST(created_at AS DATETIME), \
    CAST(updated_at AS DATETIME)";

fn entry_from_row(row: &MySqlRow) -> Result<PayrollEntryRecord, PayrollError> {
    Ok(PayrollEntryRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row
            .try_get::<Option<i64>, _>(1)
            .map_err(other)?
            .unwrap_or(0),
        payroll_run_id: row
            .try_get::<Option<i64>, _>(2)
            .map_err(other)?
            .unwrap_or(0),
        employee_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(other)?
            .unwrap_or(0),
        hours_worked: row
            .try_get::<Option<f64>, _>(4)
            .map_err(other)?
            .unwrap_or(0.0),
        overtime_hours: row
            .try_get::<Option<f64>, _>(5)
            .map_err(other)?
            .unwrap_or(0.0),
        base_pay_cents: decimal_to_cents_opt(row.try_get::<Option<String>, _>(6).map_err(other)?),
        overtime_pay_cents: decimal_to_cents_opt(
            row.try_get::<Option<String>, _>(7).map_err(other)?,
        ),
        bonuses_cents: decimal_to_cents_opt(row.try_get::<Option<String>, _>(8).map_err(other)?),
        deductions_cents: decimal_to_cents_opt(row.try_get::<Option<String>, _>(9).map_err(other)?),
        net_pay_cents: decimal_to_cents_opt(row.try_get::<Option<String>, _>(10).map_err(other)?),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(11).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
    })
}

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl PayrollRepository for SqlxPayrollRepository {
    async fn get_payroll_config(
        &self,
        business_id: i64,
    ) -> Result<Option<PayrollConfigRecord>, PayrollError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    period_type, CAST(pay_day_of_month AS SIGNED), CAST(overtime_enabled AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_payroll_config WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        match row {
            Some(row) => config_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn upsert_payroll_config(
        &self,
        business_id: i64,
        config: &PayrollConfigRecord,
    ) -> Result<(), PayrollError> {
        sqlx::query(
            "INSERT INTO hr_payroll_config \
             (owner_id, business_id, period_type, pay_day_of_month, overtime_enabled) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
                 period_type = VALUES(period_type), \
                 pay_day_of_month = VALUES(pay_day_of_month), \
                 overtime_enabled = VALUES(overtime_enabled)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&config.period_type)
        .bind(config.pay_day_of_month)
        .bind(config.overtime_enabled)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn list_all_payroll_configs(&self) -> Result<Vec<PayrollConfigRecord>, PayrollError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    period_type, CAST(pay_day_of_month AS SIGNED), CAST(overtime_enabled AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_payroll_config ORDER BY business_id LIMIT 5000",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut configs = Vec::with_capacity(rows.len());
        for row in rows {
            configs.push(config_from_row(&row)?);
        }
        Ok(configs)
    }

    async fn list_payroll_runs(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError> {
        let query = format!(
            "SELECT {RUN_COLUMNS} FROM hr_payroll_runs WHERE business_id = ? \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(limit as i64)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut runs = Vec::with_capacity(rows.len());
        for row in rows {
            runs.push(run_from_row(&row)?);
        }
        if let Some(total) = total_from_page(runs.len(), limit, offset) {
            return Ok((runs, total));
        }
        let total: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM hr_payroll_runs WHERE business_id = ?")
                .bind(business_id)
                .fetch_one(&self.pool)
                .await
                .map_err(other)?;
        Ok((runs, total))
    }

    async fn get_payroll_run(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<Option<PayrollRunRecord>, PayrollError> {
        let query = format!(
            "SELECT {RUN_COLUMNS} FROM hr_payroll_runs WHERE business_id = ? AND id = ? LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(run_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => run_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn get_payroll_run_by_period(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Option<PayrollRunRecord>, PayrollError> {
        let query = format!(
            "SELECT {RUN_COLUMNS} FROM hr_payroll_runs \
             WHERE business_id = ? AND period_start = ? AND period_end = ? ORDER BY id ASC LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(period_start)
            .bind(period_end)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => run_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn create_payroll_run_with_entries(
        &self,
        business_id: i64,
        mut run: PayrollRunRecord,
        mut entries: Vec<PayrollEntryRecord>,
    ) -> Result<(PayrollRunRecord, Vec<PayrollEntryRecord>), PayrollError> {
        let mut transaction = self.pool.begin().await.map_err(other)?;
        let result = sqlx::query(
            "INSERT INTO hr_payroll_runs \
             (owner_id, business_id, period_start, period_end, status, created_by, total_gross, total_net) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&run.period_start)
        .bind(&run.period_end)
        .bind(&run.status)
        .bind(run.created_by)
        .bind(cents_decimal(run.total_gross_cents))
        .bind(cents_decimal(run.total_net_cents))
        .execute(&mut *transaction)
        .await;
        let result = match result {
            Ok(value) => value,
            Err(error) if is_duplicate_key(&error) => {
                return Err(PayrollError::PayrollRunAlreadyExists)
            }
            Err(error) => return Err(other(error)),
        };
        let run_id = result.last_insert_id() as i64;
        run.id = run_id;
        run.owner_id = business_id;
        run.business_id = business_id;
        for chunk in entries.chunks(INSERT_CHUNK_ROWS) {
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO hr_payroll_entries \
                 (owner_id, business_id, payroll_run_id, employee_id, hours_worked, overtime_hours, \
                  base_pay, overtime_pay, bonuses, deductions, net_pay) ",
            );
            insert.push_values(chunk, |mut row, entry| {
                row.push_bind(business_id)
                    .push_bind(business_id)
                    .push_bind(run_id)
                    .push_bind(entry.employee_id)
                    .push_bind(format!("{:.2}", entry.hours_worked))
                    .push_bind(format!("{:.2}", entry.overtime_hours))
                    .push_bind(cents_decimal(entry.base_pay_cents))
                    .push_bind(cents_decimal(entry.overtime_pay_cents))
                    .push_bind(cents_decimal(entry.bonuses_cents))
                    .push_bind(cents_decimal(entry.deductions_cents))
                    .push_bind(cents_decimal(entry.net_pay_cents));
            });
            insert
                .build()
                .execute(&mut *transaction)
                .await
                .map_err(other)?;
        }
        if !entries.is_empty() {
            let ids: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
                "SELECT CAST(employee_id AS SIGNED), CAST(id AS SIGNED) FROM hr_payroll_entries \
                 WHERE business_id = ? AND payroll_run_id = ?",
            )
            .bind(business_id)
            .bind(run_id)
            .fetch_all(&mut *transaction)
            .await
            .map_err(other)?
            .into_iter()
            .collect();
            for entry in entries.iter_mut() {
                entry.id = *ids
                    .get(&entry.employee_id)
                    .ok_or_else(|| other("payroll entry was not saved"))?;
                entry.owner_id = business_id;
                entry.payroll_run_id = run_id;
            }
        }
        transaction.commit().await.map_err(other)?;
        Ok((run, entries))
    }

    async fn list_payroll_entries(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<Vec<PayrollEntryRecord>, PayrollError> {
        let query = format!(
            "SELECT {ENTRY_COLUMNS} FROM hr_payroll_entries \
             WHERE business_id = ? AND payroll_run_id = ? ORDER BY employee_id"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(run_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            entries.push(entry_from_row(&row)?);
        }
        Ok(entries)
    }

    async fn list_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, Vec<PayrollEntryRecord>>, PayrollError> {
        let mut entries: HashMap<i64, Vec<PayrollEntryRecord>> = HashMap::new();
        if run_ids.is_empty() {
            return Ok(entries);
        }
        let placeholders = vec!["?"; run_ids.len()].join(",");
        let query = format!(
            "SELECT {ENTRY_COLUMNS} FROM hr_payroll_entries \
             WHERE business_id = ? AND payroll_run_id IN ({placeholders}) \
             ORDER BY payroll_run_id, employee_id"
        );
        let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        for run_id in run_ids {
            statement = statement.bind(*run_id);
        }
        for row in statement.fetch_all(&self.pool).await.map_err(other)? {
            let entry = entry_from_row(&row)?;
            entries.entry(entry.payroll_run_id).or_default().push(entry);
        }
        Ok(entries)
    }

    async fn count_payroll_entries_by_run(
        &self,
        business_id: i64,
        run_ids: &[i64],
    ) -> Result<HashMap<i64, i64>, PayrollError> {
        if run_ids.is_empty() {
            return Ok(HashMap::new());
        }
        // Counted run by run: grouping the entries makes MySQL read every run the business has had.
        let placeholders = vec!["?"; run_ids.len()].join(",");
        let query = format!(
            "SELECT CAST(r.id AS SIGNED), \
                    (SELECT COUNT(*) FROM hr_payroll_entries e WHERE e.business_id = r.business_id AND e.payroll_run_id = r.id) \
             FROM hr_payroll_runs r WHERE r.business_id = ? AND r.id IN ({placeholders})"
        );
        let mut statement =
            sqlx::query_as::<_, (i64, i64)>(sqlx::AssertSqlSafe(query)).bind(business_id);
        for run_id in run_ids {
            statement = statement.bind(*run_id);
        }
        let counts = statement.fetch_all(&self.pool).await.map_err(other)?;
        Ok(counts.into_iter().collect())
    }

    async fn list_payroll_runs_for_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<PayrollRunRecord>, i64), PayrollError> {
        let rows = sqlx::query(
            "SELECT CAST(r.id AS SIGNED), CAST(r.owner_id AS SIGNED), CAST(r.business_id AS SIGNED), \
                    CAST(r.period_start AS CHAR), CAST(r.period_end AS CHAR), r.status, \
                    CAST(r.created_by AS SIGNED), CAST(r.approved_by AS SIGNED), CAST(r.exported_at AS DATETIME) AS exported_at, \
                    CAST(r.total_gross AS CHAR), CAST(r.total_net AS CHAR), CAST(r.created_at AS DATETIME) AS created_at, CAST(r.updated_at AS DATETIME) AS updated_at \
             FROM hr_payroll_runs r \
             JOIN hr_payroll_entries e ON e.payroll_run_id = r.id AND e.business_id = r.business_id \
             WHERE r.business_id = ? AND e.employee_id = ? AND r.status IN (?, ?) \
             ORDER BY r.created_at DESC, r.id DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind("approved")
        .bind("exported")
        .bind(limit as i64)
        .bind(offset as i64)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut runs = Vec::with_capacity(rows.len());
        for row in rows {
            runs.push(run_from_row(&row)?);
        }
        if let Some(total) = total_from_page(runs.len(), limit, offset) {
            return Ok((runs, total));
        }
        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hr_payroll_runs r \
             JOIN hr_payroll_entries e ON e.payroll_run_id = r.id AND e.business_id = r.business_id \
             WHERE r.business_id = ? AND e.employee_id = ? AND r.status IN (?, ?)",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind("approved")
        .bind("exported")
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        Ok((runs, total))
    }

    async fn get_payroll_entry_for_employee(
        &self,
        business_id: i64,
        run_id: i64,
        employee_id: i64,
    ) -> Result<Option<PayrollEntryRecord>, PayrollError> {
        let query = format!(
            "SELECT {ENTRY_COLUMNS} FROM hr_payroll_entries \
             WHERE business_id = ? AND payroll_run_id = ? AND employee_id = ? LIMIT 1"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(run_id)
            .bind(employee_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => entry_from_row(&row).map(Some),
            None => Ok(None),
        }
    }

    async fn set_payroll_run_approved(
        &self,
        business_id: i64,
        run_id: i64,
        approver_id: i64,
    ) -> Result<(), PayrollError> {
        let result = sqlx::query(
            "UPDATE hr_payroll_runs SET status = 'approved', approved_by = ? \
             WHERE business_id = ? AND id = ? AND status = 'in_review'",
        )
        .bind(approver_id)
        .bind(business_id)
        .bind(run_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() != 1 {
            return Err(PayrollError::PayrollRunNotApprovable);
        }
        Ok(())
    }

    async fn set_payroll_run_exported(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError> {
        let result = sqlx::query(
            "UPDATE hr_payroll_runs SET status = 'exported', exported_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND id = ? AND status = 'exporting' AND exported_at IS NULL",
        )
        .bind(business_id)
        .bind(run_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() != 1 {
            return Err(PayrollError::PayrollRunNotApproved);
        }
        Ok(())
    }

    async fn claim_payroll_run_for_export(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError> {
        let result = sqlx::query(
            "UPDATE hr_payroll_runs SET status = 'exporting' \
             WHERE business_id = ? AND id = ? AND status = 'approved' AND exported_at IS NULL",
        )
        .bind(business_id)
        .bind(run_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 1 {
            return Ok(());
        }
        let run = self
            .get_payroll_run(business_id, run_id)
            .await?
            .ok_or(PayrollError::PayrollRunNotFound)?;
        if run.status == "exported" || run.exported_at.is_some() {
            return Err(PayrollError::PayrollAlreadyExported);
        }
        if run.status == "exporting" {
            return Err(PayrollError::PayrollExportInProgress);
        }
        Err(PayrollError::PayrollRunNotApproved)
    }

    async fn release_payroll_run_export_claim(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<(), PayrollError> {
        sqlx::query(
            "UPDATE hr_payroll_runs SET status = 'approved' \
             WHERE business_id = ? AND id = ? AND status = 'exporting' AND exported_at IS NULL",
        )
        .bind(business_id)
        .bind(run_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn count_inactive_payroll_employees(
        &self,
        business_id: i64,
        run_id: i64,
    ) -> Result<i64, PayrollError> {
        sqlx::query_scalar(
            "SELECT COUNT(*) FROM hr_payroll_entries e \
             LEFT JOIN hr_employees emp ON emp.business_id = e.business_id AND emp.id = e.employee_id \
             WHERE e.business_id = ? AND e.payroll_run_id = ? \
               AND (emp.id IS NULL OR emp.status <> 'active')",
        )
        .bind(business_id)
        .bind(run_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)
    }

    async fn list_approved_timesheet_summaries(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<TimesheetSummary>, PayrollError> {
        let rows = sqlx::query(
            "SELECT CAST(t.employee_id AS SIGNED), \
                    CAST(ROUND(SUM(\
                        (SELECT COALESCE(SUM(e.duration_minutes), 0) \
                         FROM hr_time_entries e \
                         WHERE e.business_id = t.business_id AND e.employee_id = t.employee_id \
                           AND e.date >= t.period_start AND e.date <= t.period_end) * \
                        (DATEDIFF(LEAST(t.period_end, ?), GREATEST(t.period_start, ?)) + 1) / \
                        (DATEDIFF(t.period_end, t.period_start) + 1)\
                    ), 0) AS SIGNED) AS total_minutes \
             FROM hr_timesheets t \
             WHERE t.business_id = ? AND t.status IN ('approved', 'locked') \
               AND t.period_start <= ? AND t.period_end >= ? \
             GROUP BY t.employee_id",
        )
        .bind(period_end)
        .bind(period_start)
        .bind(business_id)
        .bind(period_end)
        .bind(period_start)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            summaries.push(TimesheetSummary {
                employee_id: row.try_get::<i64, _>(0).map_err(other)?,
                total_minutes: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(other)?
                    .unwrap_or(0) as i32,
            });
        }
        Ok(summaries)
    }

    async fn list_approved_overtime_summaries(
        &self,
        business_id: i64,
        period_start: &str,
        period_end: &str,
    ) -> Result<Vec<OvertimeSummary>, PayrollError> {
        let rows = sqlx::query(
            "SELECT CAST(employee_id AS SIGNED), \
                    CAST(COALESCE(SUM(planned_extra_minutes), 0) AS SIGNED), \
                    CAST(COALESCE(SUM(planned_extra_minutes * COALESCE(multiplier_applied, 0)), 0) AS DOUBLE), \
                    CAST(COALESCE(SUM(CASE WHEN multiplier_applied IS NULL THEN planned_extra_minutes ELSE 0 END), 0) AS DOUBLE) \
             FROM hr_overtime_requests \
             WHERE business_id = ? AND status = 'approved' AND date >= ? AND date <= ? \
             GROUP BY employee_id",
        )
        .bind(business_id)
        .bind(period_start)
        .bind(period_end)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            summaries.push(OvertimeSummary {
                employee_id: row.try_get::<i64, _>(0).map_err(other)?,
                total_minutes: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(other)?
                    .unwrap_or(0) as i32,
                weighted_minutes: row
                    .try_get::<Option<f64>, _>(2)
                    .map_err(other)?
                    .unwrap_or(0.0),
                unweighted_minutes: row
                    .try_get::<Option<f64>, _>(3)
                    .map_err(other)?
                    .unwrap_or(0.0),
            });
        }
        Ok(summaries)
    }

    async fn list_employee_pay_info(
        &self,
        business_id: i64,
    ) -> Result<Vec<EmployeePayInfo>, PayrollError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(salary AS CHAR), CAST(hourly_rate AS CHAR) \
             FROM hr_employees WHERE business_id = ? AND status = 'active' \
             ORDER BY id",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut employees = Vec::with_capacity(rows.len());
        for row in rows {
            let hourly_cents =
                decimal_to_cents_opt(row.try_get::<Option<String>, _>(2).map_err(other)?);
            let salary_cents =
                decimal_to_cents_opt(row.try_get::<Option<String>, _>(1).map_err(other)?);
            let pay_type = if hourly_cents > 0 && salary_cents == 0 {
                "hourly".to_string()
            } else {
                "monthly".to_string()
            };
            employees.push(EmployeePayInfo {
                employee_id: row.try_get::<i64, _>(0).map_err(other)?,
                pay_type,
                hourly_rate_cents: hourly_cents,
                monthly_salary_cents: salary_cents,
            });
        }
        Ok(employees)
    }

    async fn get_overtime_config(&self, business_id: i64) -> Result<Option<f64>, PayrollError> {
        let row = sqlx::query(
            "SELECT CAST(default_multiplier AS CHAR) FROM hr_overtime_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let raw = row
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default();
        let value = raw.trim().parse::<f64>().unwrap_or(0.0);
        Ok(Some(value))
    }

    async fn list_payroll_records(
        &self,
        business_id: i64,
        period_label: &str,
    ) -> Result<Vec<LegacyPayrollRecord>, PayrollError> {
        let base = "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(staff_id AS SIGNED), \
                    CAST(period_start AS CHAR), CAST(period_end AS CHAR), period_label, \
                    CAST(regular_hours AS DOUBLE), CAST(overtime_hours AS DOUBLE), \
                    CAST(base_pay AS DOUBLE), CAST(overtime_pay AS DOUBLE), CAST(bonuses AS DOUBLE), \
                    CAST(deductions AS DOUBLE), CAST(tax_withheld AS DOUBLE), CAST(net_pay AS DOUBLE), \
                    status, CAST(paid_at AS DATETIME) AS paid_at, notes, CAST(created_at AS DATETIME) AS created_at \
                    FROM hr_payroll_records WHERE business_id = ?";
        let rows = if period_label.is_empty() {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "{base} ORDER BY period_start DESC, staff_id ASC, id ASC LIMIT 200"
            )))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?
        } else {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "{base} AND period_label = ? ORDER BY period_start DESC, staff_id ASC, id ASC"
            )))
            .bind(business_id)
            .bind(period_label)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?
        };
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(LegacyPayrollRecord {
                id: row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(other)?
                    .unwrap_or(0),
                owner_id: row
                    .try_get::<Option<i64>, _>(1)
                    .map_err(other)?
                    .unwrap_or(0),
                staff_id: row
                    .try_get::<Option<i64>, _>(2)
                    .map_err(other)?
                    .unwrap_or(0),
                period_start: parse_optional_date(
                    row.try_get::<Option<String>, _>(3).map_err(other)?,
                ),
                period_end: parse_optional_date(
                    row.try_get::<Option<String>, _>(4).map_err(other)?,
                ),
                period_label: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(other)?
                    .unwrap_or_default(),
                regular_hours: row
                    .try_get::<Option<f64>, _>(6)
                    .map_err(other)?
                    .unwrap_or(0.0),
                overtime_hours: row
                    .try_get::<Option<f64>, _>(7)
                    .map_err(other)?
                    .unwrap_or(0.0),
                base_pay: row
                    .try_get::<Option<f64>, _>(8)
                    .map_err(other)?
                    .unwrap_or(0.0),
                overtime_pay: row
                    .try_get::<Option<f64>, _>(9)
                    .map_err(other)?
                    .unwrap_or(0.0),
                bonuses: row
                    .try_get::<Option<f64>, _>(10)
                    .map_err(other)?
                    .unwrap_or(0.0),
                deductions: row
                    .try_get::<Option<f64>, _>(11)
                    .map_err(other)?
                    .unwrap_or(0.0),
                tax_withheld: row
                    .try_get::<Option<f64>, _>(12)
                    .map_err(other)?
                    .unwrap_or(0.0),
                net_pay: row
                    .try_get::<Option<f64>, _>(13)
                    .map_err(other)?
                    .unwrap_or(0.0),
                status: row
                    .try_get::<Option<String>, _>(14)
                    .map_err(other)?
                    .unwrap_or_default(),
                paid_at: parse_optional_datetime(
                    row.try_get::<Option<NaiveDateTime>, _>(15).map_err(other)?,
                ),
                notes: row
                    .try_get::<Option<String>, _>(16)
                    .map_err(other)?
                    .unwrap_or_default(),
                created_at: row.try_get::<Option<NaiveDateTime>, _>(17).map_err(other)?,
            });
        }
        Ok(records)
    }

    async fn get_completed_shifts_for_period(
        &self,
        business_id: i64,
        period_start: NaiveDate,
        period_end: NaiveDate,
    ) -> Result<Vec<ShiftSummary>, PayrollError> {
        let from = period_start.format("%Y-%m-%d").to_string();
        let to = period_end.format("%Y-%m-%d").to_string();
        let rows = sqlx::query(
            "SELECT CAST(staff_id AS SIGNED), \
                    CAST(COALESCE(SUM(hours_worked), 0) AS DOUBLE), \
                    CAST(COALESCE(SUM(overtime_hours), 0) AS DOUBLE) \
             FROM hr_shifts \
             WHERE business_id = ? AND status = 'completed' AND date >= ? AND date <= ? \
             GROUP BY staff_id ORDER BY staff_id",
        )
        .bind(business_id)
        .bind(&from)
        .bind(&to)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            summaries.push(ShiftSummary {
                staff_id: row
                    .try_get::<Option<i64>, _>(0)
                    .map_err(other)?
                    .unwrap_or(0),
                total_hours: row
                    .try_get::<Option<f64>, _>(1)
                    .map_err(other)?
                    .unwrap_or(0.0),
                total_overtime_hours: row
                    .try_get::<Option<f64>, _>(2)
                    .map_err(other)?
                    .unwrap_or(0.0),
            });
        }
        Ok(summaries)
    }

    async fn get_staff_pay_rates_by_ids(
        &self,
        business_id: i64,
        staff_ids: &[i64],
    ) -> Result<HashMap<i64, StaffPayRates>, PayrollError> {
        let mut rates = HashMap::new();
        if staff_ids.is_empty() {
            return Ok(rates);
        }
        let placeholders = vec!["?"; staff_ids.len()].join(",");
        let query = format!(
            "SELECT CAST(id AS SIGNED), CAST(salary AS CHAR), CAST(hourly_rate AS CHAR), \
                    CAST(overtime_rate AS CHAR) \
             FROM hr_staff WHERE business_id = ? AND id IN ({placeholders})"
        );
        let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        for staff_id in staff_ids {
            statement = statement.bind(*staff_id);
        }
        let rows = statement.fetch_all(&self.pool).await.map_err(other)?;
        for row in rows {
            let id = row.try_get::<i64, _>(0).map_err(other)?;
            rates.insert(
                id,
                StaffPayRates {
                    salary: parse_f64(row.try_get::<Option<String>, _>(1).map_err(other)?),
                    hourly_rate: parse_f64(row.try_get::<Option<String>, _>(2).map_err(other)?),
                    overtime_rate: parse_f64(row.try_get::<Option<String>, _>(3).map_err(other)?),
                },
            );
        }
        Ok(rates)
    }

    async fn get_default_overtime_multiplier(
        &self,
        business_id: i64,
    ) -> Result<Option<f64>, PayrollError> {
        let row = sqlx::query(
            "SELECT CAST(default_multiplier AS CHAR) FROM hr_overtime_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let raw = row
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default();
        raw.trim()
            .parse::<f64>()
            .map(Some)
            .map_err(|error| PayrollError::Other(error.to_string()))
    }

    async fn create_payroll_records(
        &self,
        business_id: i64,
        records: &[PayrollRecordInput],
    ) -> Result<i32, PayrollError> {
        if records.is_empty() {
            return Ok(0);
        }
        let first = &records[0];
        for record in &records[1..] {
            if record.period_start != first.period_start
                || record.period_end != first.period_end
                || record.period_label != first.period_label
            {
                return Err(PayrollError::Other(
                    "payroll records must all cover the same period".to_string(),
                ));
            }
        }
        let period_start = first.period_start.format("%Y-%m-%d").to_string();
        let period_end = first.period_end.format("%Y-%m-%d").to_string();
        let mut transaction = self.pool.begin().await.map_err(other)?;
        let existing = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(staff_id AS SIGNED), status \
             FROM hr_payroll_records \
             WHERE business_id = ? AND period_start = ? AND period_end = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(&period_start)
        .bind(&period_end)
        .fetch_all(&mut *transaction)
        .await
        .map_err(other)?;
        for row in &existing {
            let status = row
                .try_get::<Option<String>, _>(2)
                .map_err(other)?
                .unwrap_or_default();
            if status == "paid" {
                return Err(PayrollError::PeriodAlreadyPaid);
            }
        }
        sqlx::query(
            "DELETE FROM hr_payroll_records WHERE business_id = ? AND period_label = ? AND status <> 'paid'",
        )
        .bind(business_id)
        .bind(&first.period_label)
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        for chunk in records.chunks(INSERT_CHUNK_ROWS) {
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO hr_payroll_records \
                 (owner_id, business_id, staff_id, period_start, period_end, period_label, \
                  regular_hours, overtime_hours, base_pay, overtime_pay, net_pay) ",
            );
            insert.push_values(chunk, |mut row, record| {
                row.push_bind(business_id)
                    .push_bind(business_id)
                    .push_bind(record.staff_id)
                    .push_bind(&period_start)
                    .push_bind(&period_end)
                    .push_bind(&record.period_label)
                    .push_bind(format!("{}", record.regular_hours))
                    .push_bind(format!("{}", record.overtime_hours))
                    .push_bind(format!("{:.2}", record.base_pay))
                    .push_bind(format!("{:.2}", record.overtime_pay))
                    .push_bind(format!("{:.2}", record.net_pay));
            });
            match insert.build().execute(&mut *transaction).await {
                Ok(_) => {}
                Err(error) if is_duplicate_key(&error) => return Err(PayrollError::PeriodConflict),
                Err(error) => return Err(other(error)),
            }
        }
        transaction.commit().await.map_err(other)?;
        Ok(records.len() as i32)
    }

    async fn mark_payroll_paid(
        &self,
        business_id: i64,
        payroll_id: i64,
    ) -> Result<(), PayrollError> {
        let mut transaction = self.pool.begin().await.map_err(other)?;
        let period = sqlx::query(
            "SELECT CAST(period_start AS CHAR), CAST(period_end AS CHAR) \
             FROM hr_payroll_records WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(payroll_id)
        .bind(business_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(other)?;
        let Some(period) = period else {
            return Err(PayrollError::RecordNotFound);
        };
        let period_start = period
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default();
        let period_end = period
            .try_get::<Option<String>, _>(1)
            .map_err(other)?
            .unwrap_or_default();
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(staff_id AS SIGNED), status \
             FROM hr_payroll_records \
             WHERE business_id = ? AND period_start = ? AND period_end = ? FOR UPDATE",
        )
        .bind(business_id)
        .bind(&period_start)
        .bind(&period_end)
        .fetch_all(&mut *transaction)
        .await
        .map_err(other)?;
        let mut found = false;
        let mut staff_id = 0_i64;
        for row in &rows {
            let id = row
                .try_get::<Option<i64>, _>(0)
                .map_err(other)?
                .unwrap_or(0);
            if id != payroll_id {
                continue;
            }
            found = true;
            staff_id = row
                .try_get::<Option<i64>, _>(1)
                .map_err(other)?
                .unwrap_or(0);
            let status = row
                .try_get::<Option<String>, _>(2)
                .map_err(other)?
                .unwrap_or_default();
            if status == "paid" {
                return Err(PayrollError::RecordAlreadyPaid);
            }
        }
        if !found {
            return Err(PayrollError::RecordNotFound);
        }
        for row in &rows {
            let id = row
                .try_get::<Option<i64>, _>(0)
                .map_err(other)?
                .unwrap_or(0);
            let row_staff = row
                .try_get::<Option<i64>, _>(1)
                .map_err(other)?
                .unwrap_or(0);
            let status = row
                .try_get::<Option<String>, _>(2)
                .map_err(other)?
                .unwrap_or_default();
            if id != payroll_id && row_staff == staff_id && status == "paid" {
                return Err(PayrollError::RecordHasPaidSibling);
            }
        }
        let result = sqlx::query(
            "UPDATE hr_payroll_records SET status = 'paid', paid_at = NOW() \
             WHERE id = ? AND business_id = ? AND status != 'paid'",
        )
        .bind(payroll_id)
        .bind(business_id)
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(PayrollError::RecordAlreadyPaid);
        }
        transaction.commit().await.map_err(other)?;
        Ok(())
    }
}

/// The accounts a payroll entry posts to. Any that were never set are looked up by name, or
/// created the first time they are needed.
async fn payroll_accounts(
    transaction: &mut sqlx::Transaction<'_, MySql>,
    owner_id: i64,
    business_id: i64,
    with_deductions: bool,
) -> Result<[i64; 3], PayrollError> {
    // Holds the business's row until commit, so two exports cannot both create the accounts.
    sqlx::query(
        "INSERT INTO finance_payroll_account_mappings \
         (business_id, expense_account_id, payable_account_id) VALUES (?, 0, 0) \
         ON DUPLICATE KEY UPDATE business_id = VALUES(business_id)",
    )
    .bind(business_id)
    .execute(&mut **transaction)
    .await
    .map_err(other)?;
    let (expense, payable, deductions): (i64, i64, i64) = sqlx::query_as(
        "SELECT expense_account_id, payable_account_id, COALESCE(deductions_payable_account_id, 0) \
         FROM finance_payroll_account_mappings WHERE business_id = ? FOR UPDATE",
    )
    .bind(business_id)
    .fetch_one(&mut **transaction)
    .await
    .map_err(other)?;
    let mut ids = [expense, payable, deductions];
    let wanted = [
        ("Payroll Expense", "6100", "expense"),
        ("Payroll Payable", "2100", "liability"),
        ("Payroll Deductions Payable", "2110", "liability"),
    ];
    let used = if with_deductions { 3 } else { 2 };
    let mut changed = false;
    for (id, (name, code, kind)) in ids.iter_mut().zip(wanted).take(used) {
        if *id > 0 {
            lock_payroll_account(transaction, business_id, *id, kind).await?;
        } else {
            *id = find_or_create_account(transaction, owner_id, business_id, name, code, kind)
                .await
                .map_err(other)?;
            changed = true;
        }
    }
    if changed {
        sqlx::query(
            "UPDATE finance_payroll_account_mappings SET expense_account_id = ?, \
             payable_account_id = ?, deductions_payable_account_id = NULLIF(?, 0) \
             WHERE business_id = ?",
        )
        .bind(ids[0])
        .bind(ids[1])
        .bind(ids[2])
        .bind(business_id)
        .execute(&mut **transaction)
        .await
        .map_err(other)?;
    }
    Ok(ids)
}

async fn find_or_create_account(
    transaction: &mut sqlx::Transaction<'_, MySql>,
    owner_id: i64,
    business_id: i64,
    name: &str,
    code: &str,
    kind: &str,
) -> sqlx::Result<i64> {
    let found = sqlx::query_scalar(
        "SELECT id FROM finance_accounts \
         WHERE business_id = ? AND name = ? AND type = ? AND is_active = TRUE \
         ORDER BY id LIMIT 1",
    )
    .bind(business_id)
    .bind(name)
    .bind(kind)
    .fetch_optional(&mut **transaction)
    .await?;
    if let Some(id) = found {
        return Ok(id);
    }
    let code_taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance_accounts WHERE business_id = ? AND code = ?)",
    )
    .bind(business_id)
    .bind(code)
    .fetch_one(&mut **transaction)
    .await?;
    let created = sqlx::query(
        "INSERT INTO finance_accounts \
         (owner_id, business_id, name, code, type, currency, balance, is_active) \
         VALUES (?, ?, ?, ?, ?, \
         COALESCE((SELECT NULLIF(currency, '') FROM businesses WHERE id = ?), 'USD'), 0, TRUE)",
    )
    .bind(owner_id)
    .bind(business_id)
    .bind(name)
    .bind((!code_taken).then_some(code))
    .bind(kind)
    .bind(business_id)
    .execute(&mut **transaction)
    .await?;
    Ok(created.last_insert_id() as i64)
}

async fn lock_payroll_account(
    transaction: &mut sqlx::Transaction<'_, MySql>,
    business_id: i64,
    account_id: i64,
    account_type: &str,
) -> Result<(), PayrollError> {
    sqlx::query(
        "SELECT id FROM finance_accounts \
         WHERE id = ? AND business_id = ? AND type = ? AND is_active = TRUE FOR UPDATE",
    )
    .bind(account_id)
    .bind(business_id)
    .bind(account_type)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(other)?
    .map(|_| ())
    .ok_or(PayrollError::PayrollAccountUnavailable)
}

fn facility_from_float64(value: f64) -> Result<i64, PayrollError> {
    if !value.is_finite() {
        return Err(PayrollError::Other("invalid monetary amount".to_string()));
    }
    let raw = format!("{value}");
    onion_platform::money::from_string(&raw)
        .ok_or_else(|| PayrollError::Other("invalid monetary amount".to_string()))
}

#[async_trait]
impl FinanceJournalPoster for SqlxPayrollRepository {
    async fn post_payroll_journal(&self, input: PayrollJournalEntry) -> Result<(), PayrollError> {
        if input.owner_id <= 0 || input.business_id <= 0 || input.run_id <= 0 {
            return Err(PayrollError::Other(
                "payroll journal owner, business, and run IDs must be positive".to_string(),
            ));
        }
        if input.total_gross <= 0.0 || input.total_net <= 0.0 {
            return Err(PayrollError::PayrollNothingToPost);
        }
        if input.total_net > input.total_gross {
            return Err(PayrollError::Other(
                "payroll journal net total must be no greater than gross total".to_string(),
            ));
        }
        if NaiveDate::parse_from_str(&input.period_start, "%Y-%m-%d").is_err() {
            return Err(PayrollError::Other(
                "payroll journal period start must be in YYYY-MM-DD format".to_string(),
            ));
        }
        if NaiveDate::parse_from_str(&input.period_end, "%Y-%m-%d").is_err() {
            return Err(PayrollError::Other(
                "payroll journal period end must be in YYYY-MM-DD format".to_string(),
            ));
        }
        let mut transaction = onion_platform::database::begin_read_committed(&self.pool)
            .await
            .map_err(other)?;
        let existing = sqlx::query(
            "SELECT CAST(id AS SIGNED), status FROM finance_journal_entries \
             WHERE business_id = ? AND source_type = 'payroll_run' AND source_id = ? FOR UPDATE",
        )
        .bind(input.business_id)
        .bind(input.run_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(other)?;
        if let Some(row) = existing {
            let entry_id = row.try_get::<i64, _>(0).map_err(other)?;
            let status = row
                .try_get::<Option<String>, _>(1)
                .map_err(other)?
                .unwrap_or_default();
            if status == "draft" {
                sqlx::query(
                    "UPDATE finance_journal_entries SET status = 'posted', posted_at = CURRENT_TIMESTAMP \
                     WHERE id = ? AND business_id = ? AND status = 'draft'",
                )
                .bind(entry_id)
                .bind(input.business_id)
                .execute(&mut *transaction)
                .await
                .map_err(other)?;
            }
            transaction.commit().await.map_err(other)?;
            return Ok(());
        }
        let gross = facility_from_float64(input.total_gross)
            .map_err(|error| PayrollError::Other(format!("payroll gross: {error}")))?;
        let net = facility_from_float64(input.total_net)
            .map_err(|error| PayrollError::Other(format!("payroll net: {error}")))?;
        let deductions = gross - net;
        if deductions < 0 {
            return Err(PayrollError::Other(format!(
                "payroll deductions cannot be negative: gross={} net={}",
                cents_decimal(gross),
                cents_decimal(net)
            )));
        }
        let [expense, payable, deductions_account] = payroll_accounts(
            &mut transaction,
            input.owner_id,
            input.business_id,
            deductions > 0,
        )
        .await?;
        let description = format!(
            "Payroll {}: {} to {}",
            input.run_id, input.period_start, input.period_end
        );
        let result = sqlx::query(
            "INSERT INTO finance_journal_entries \
             (owner_id, business_id, date, description, status, source_type, source_id, posted_at) \
             VALUES (?, ?, ?, ?, 'posted', 'payroll_run', ?, CURRENT_TIMESTAMP)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.period_end)
        .bind(description)
        .bind(input.run_id)
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        let entry_id = result.last_insert_id() as i64;
        sqlx::query(
            "INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) \
             VALUES (?, ?, ?, '0')",
        )
        .bind(entry_id)
        .bind(expense)
        .bind(cents_decimal(gross))
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        sqlx::query(
            "INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) \
             VALUES (?, ?, '0', ?)",
        )
        .bind(entry_id)
        .bind(payable)
        .bind(cents_decimal(net))
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        if deductions > 0 {
            sqlx::query(
                "INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) \
                 VALUES (?, ?, '0', ?)",
            )
            .bind(entry_id)
            .bind(deductions_account)
            .bind(cents_decimal(deductions))
            .execute(&mut *transaction)
            .await
            .map_err(other)?;
        }
        transaction.commit().await.map_err(other)?;
        Ok(())
    }
}

#[cfg(test)]
mod batch_tests;
