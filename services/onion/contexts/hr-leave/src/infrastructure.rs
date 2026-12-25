use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::{QueryBuilder, Row};

use crate::application::{LeaveRepository, MAX_LISTED_LEAVE_BALANCES};
use crate::domain::{
    yearly_allowance, ApprovalChainInfo, ApprovalLevelInfo, EmployeeRef, LeaveBalanceError,
    LeaveBalanceRecord, LeaveDayAllocation, LeaveError, LeaveRequestRecord, LeaveTypePatch,
    LeaveTypeRecord, ListLeaveRequestsParams, ListLeaveTypesParams, ACCRUAL_RULE_ANNUAL,
    ACCRUAL_RULE_MONTHLY,
};

const LEAVE_TYPE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, CAST(is_paid AS SIGNED), \
    CAST(requires_approval AS SIGNED), accrual_rule, CAST(accrual_amount AS CHAR), \
    CAST(max_carryover_days AS SIGNED), CAST(min_notice_days AS SIGNED), \
    CAST(requires_documentation_after_days AS SIGNED), CAST(is_active AS SIGNED), \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

const LEAVE_REQUEST_COLUMNS: &str = "CAST(lr.id AS SIGNED), CAST(lr.owner_id AS SIGNED), \
    CAST(lr.business_id AS SIGNED), CAST(lr.employee_id AS SIGNED), \
    CAST(lr.leave_type_id AS SIGNED), CAST(lr.start_date AS CHAR), CAST(lr.end_date AS CHAR), \
    CAST(lr.total_days AS CHAR), lr.notes, lr.status, \
    CAST(lr.current_approval_level AS SIGNED), lr.rejection_reason, \
    CAST(lr.created_at AS DATETIME) AS created_at, CAST(lr.updated_at AS DATETIME) AS updated_at";

const LEAVE_BALANCE_COLUMNS: &str = "CAST(lb.id AS SIGNED), CAST(lb.owner_id AS SIGNED), \
    CAST(lb.business_id AS SIGNED), CAST(lb.employee_id AS SIGNED), \
    CAST(lb.leave_type_id AS SIGNED), CAST(lb.year AS SIGNED), \
    CAST(lb.entitled_days AS CHAR), CAST(lb.used_days AS CHAR), \
    CAST(lb.pending_days AS CHAR), CAST(lb.last_accrual_month AS SIGNED), \
    CAST(lb.created_at AS DATETIME) AS created_at, CAST(lb.updated_at AS DATETIME) AS updated_at";

const EMPLOYEE_NAME_COLUMN: &str =
    "CONCAT(COALESCE(employee.first_name, ''), ' ', COALESCE(employee.last_name, ''))";

const LEAVE_BALANCE_SEED: &str = "INTO hr_leave_balances \
       (owner_id, business_id, employee_id, leave_type_id, year, carryover_applied) \
     SELECT employee.business_id, employee.business_id, employee.id, leave_type.id, ?, FALSE";

const MISSING_LEAVE_BALANCES: &str = "FROM hr_employees AS employee \
     JOIN hr_leave_types AS leave_type \
       ON leave_type.business_id = employee.business_id \
      AND leave_type.is_active = TRUE \
     WHERE employee.business_id = ? \
       AND employee.status <> 'terminated' \
       AND (? IS NULL OR employee.id = ?) \
       AND (? IS NULL OR leave_type.id = ?) \
       AND NOT EXISTS ( \
           SELECT 1 \
           FROM hr_leave_balances AS existing \
           WHERE existing.business_id = employee.business_id \
             AND existing.employee_id = employee.id \
             AND existing.leave_type_id = leave_type.id \
             AND existing.year = ? \
       )";

#[derive(Clone)]
pub struct SqlxLeaveRepository {
    pool: MySqlPool,
}

impl SqlxLeaveRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

async fn lock_balance_employees(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    employee: Option<i64>,
) -> Result<(), LeaveError> {
    // Lock employees before checking missing balances so simultaneous first reads
    // cannot both take gap locks on the same absent balance.
    sqlx::query(
        "SELECT COUNT(*) FROM hr_employees WHERE business_id = ? \
                 AND (? IS NULL OR id = ?) AND status <> 'terminated' FOR UPDATE",
    )
    .bind(business_id)
    .bind(employee)
    .bind(employee)
    .fetch_one(&mut **tx)
    .await
    .map_err(other)?;
    Ok(())
}

async fn balances_missing(
    conn: &mut sqlx::MySqlConnection,
    business_id: i64,
    employee: Option<i64>,
    leave_type: Option<i64>,
    year: i32,
) -> Result<bool, LeaveError> {
    let missing: i64 = if employee.is_none() && leave_type.is_none() {
        sqlx::query_scalar(ANY_MISSING_LEAVE_BALANCE)
            .bind(business_id)
            .bind(year)
            .bind(business_id)
            .bind(business_id)
            .fetch_one(conn)
            .await
    } else {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS(SELECT 1 {MISSING_LEAVE_BALANCES})"
        )))
        .bind(business_id)
        .bind(employee)
        .bind(employee)
        .bind(leave_type)
        .bind(leave_type)
        .bind(year)
        .fetch_one(conn)
        .await
    }
    .map_err(other)?;
    Ok(missing != 0)
}

async fn prepare_future_year(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    employee_id: i64,
    year: i32,
    selected_type: Option<i64>,
) -> Result<(), LeaveError> {
    let employee = nullable_id(employee_id);
    lock_balance_employees(tx, business_id, employee).await?;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT {LEAVE_BALANCE_SEED} {MISSING_LEAVE_BALANCES}"
    )))
    .bind(year)
    .bind(business_id)
    .bind(employee)
    .bind(employee)
    .bind(selected_type)
    .bind(selected_type)
    .bind(year)
    .execute(&mut **tx)
    .await
    .map_err(other)?;

    // An earlier attempt may have seeded the row without granting the allowance.
    let query = format!(
        "SELECT {LEAVE_TYPE_COLUMNS} FROM hr_leave_types \
         WHERE business_id = ? AND is_active = TRUE AND id > ? AND (? IS NULL OR id = ?) \
         ORDER BY id LIMIT 500 FOR SHARE"
    );
    let mut after = 0_i64;
    loop {
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(after)
            .bind(selected_type)
            .bind(selected_type)
            .fetch_all(&mut **tx)
            .await
            .map_err(other)?;
        for row in &rows {
            let leave_type = leave_type_from_row(row)?;
            after = leave_type.id;
            let Some(days) = yearly_allowance(&leave_type) else {
                continue;
            };
            sqlx::query(
                "UPDATE hr_leave_balances AS lb \
                 SET lb.entitled_days = lb.entitled_days + ?, \
                     lb.carryover_applied = (lb.last_accrual_month = -1), \
                     lb.last_accrual_month = 12, \
                     lb.updated_at = NOW() \
                 WHERE lb.business_id = ? AND (? IS NULL OR lb.employee_id = ?) \
                   AND lb.leave_type_id = ? AND lb.year = ? AND (lb.last_accrual_month = -1 \
                   OR (lb.last_accrual_month = 0 AND lb.entitled_days = 0)) \
                   AND EXISTS (SELECT 1 FROM hr_employees AS e WHERE e.business_id = lb.business_id \
                       AND e.id = lb.employee_id AND e.status <> 'terminated')",
            )
            .bind(float_decimal(days))
            .bind(business_id)
            .bind(employee)
            .bind(employee)
            .bind(leave_type.id)
            .bind(year)
            .execute(&mut **tx)
            .await
            .map_err(other)?;
        }
        if rows.len() < 500 {
            return Ok(());
        }
    }
}

fn other(error: impl std::fmt::Display) -> LeaveError {
    LeaveError::Other(error.to_string())
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn nullable_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn parse_float(value: Option<String>) -> f64 {
    value
        .and_then(|text| if text.is_empty() { None } else { Some(text) })
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn float_decimal(value: f64) -> String {
    format!("{value:.2}")
}

fn nullable_float_decimal(value: f64) -> Option<String> {
    if value == 0.0 {
        None
    } else {
        Some(format!("{value:.2}"))
    }
}

/// Whether any current employee lacks a balance for an active leave type. It counts
/// each employee's types in one pass instead of looking every pair up. Only active
/// types count, so a balance for a disabled or deleted type cannot hide a gap.
const ANY_MISSING_LEAVE_BALANCE: &str = "SELECT EXISTS( \
     SELECT 1 FROM hr_employees AS employee \
     LEFT JOIN ( \
         SELECT lb.employee_id, COUNT(DISTINCT lb.leave_type_id) AS types \
         FROM hr_leave_types AS leave_type \
         STRAIGHT_JOIN hr_leave_balances AS lb \
           ON lb.business_id = leave_type.business_id \
          AND lb.leave_type_id = leave_type.id \
         WHERE leave_type.business_id = ? AND leave_type.is_active = TRUE AND lb.year = ? \
         GROUP BY lb.employee_id \
     ) AS held ON held.employee_id = employee.id \
     WHERE employee.business_id = ? AND employee.status <> 'terminated' \
       AND COALESCE(held.types, 0) < ( \
           SELECT COUNT(*) FROM hr_leave_types WHERE business_id = ? AND is_active = TRUE))";

/// The last page already tells how many rows there are, so it needs no count query.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

fn grants_permission(raw_permissions: &str, permission_key: &str) -> bool {
    serde_json::from_str::<HashMap<String, bool>>(raw_permissions)
        .is_ok_and(|permissions| permissions.get(permission_key).copied().unwrap_or(false))
}

fn bool_from_row(row: &MySqlRow, index: usize) -> Result<bool, LeaveError> {
    Ok(row
        .try_get::<Option<i64>, _>(index)
        .map_err(other)?
        .unwrap_or(0)
        != 0)
}

fn leave_type_from_row(row: &MySqlRow) -> Result<LeaveTypeRecord, LeaveError> {
    Ok(LeaveTypeRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        is_paid: bool_from_row(row, 4)?,
        requires_approval: bool_from_row(row, 5)?,
        accrual_rule: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        accrual_amount: parse_float(row.try_get::<Option<String>, _>(7).map_err(other)?),
        max_carryover_days: row
            .try_get::<Option<i64>, _>(8)
            .map_err(other)?
            .unwrap_or(0) as i32,
        min_notice_days: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .unwrap_or(0) as i32,
        requires_documentation_after_days: row
            .try_get::<Option<i64>, _>(10)
            .map_err(other)?
            .unwrap_or(0) as i32,
        is_active: bool_from_row(row, 11)?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(13).map_err(other)?,
    })
}

fn leave_request_from_row(
    row: &MySqlRow,
    employee_name_index: Option<usize>,
) -> Result<LeaveRequestRecord, LeaveError> {
    let employee_name = match employee_name_index {
        Some(index) => row
            .try_get::<Option<String>, _>(index)
            .map_err(other)?
            .unwrap_or_default()
            .trim()
            .to_string(),
        None => String::new(),
    };
    Ok(LeaveRequestRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        employee_id: row.try_get::<i64, _>(3).map_err(other)?,
        leave_type_id: row.try_get::<i64, _>(4).map_err(other)?,
        start_date: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        end_date: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        total_days: parse_float(row.try_get::<Option<String>, _>(7).map_err(other)?),
        notes: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        current_approval_level: row
            .try_get::<Option<i64>, _>(10)
            .map_err(other)?
            .unwrap_or(0) as i32,
        rejection_reason: row
            .try_get::<Option<String>, _>(11)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(12).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(13).map_err(other)?,
        employee_name,
    })
}

fn leave_balance_from_row(
    row: &MySqlRow,
    employee_name_index: Option<usize>,
) -> Result<LeaveBalanceRecord, LeaveError> {
    let employee_name = match employee_name_index {
        Some(index) => row
            .try_get::<Option<String>, _>(index)
            .map_err(other)?
            .unwrap_or_default()
            .trim()
            .to_string(),
        None => String::new(),
    };
    Ok(LeaveBalanceRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        employee_id: row.try_get::<i64, _>(3).map_err(other)?,
        leave_type_id: row.try_get::<i64, _>(4).map_err(other)?,
        year: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0) as i32,
        entitled_days: parse_float(row.try_get::<Option<String>, _>(6).map_err(other)?),
        used_days: parse_float(row.try_get::<Option<String>, _>(7).map_err(other)?),
        pending_days: parse_float(row.try_get::<Option<String>, _>(8).map_err(other)?),
        last_accrual_month: row
            .try_get::<Option<i64>, _>(9)
            .map_err(other)?
            .unwrap_or(0) as i32,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(10).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(11).map_err(other)?,
        employee_name,
    })
}

fn parse_optional_date_arg(value: &Option<String>) -> Result<Option<NaiveDate>, LeaveError> {
    match value {
        None => Ok(None),
        Some(text) if text.is_empty() => Ok(None),
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map(Some)
            .map_err(|error| other(format!("invalid date {text:?}: {error}"))),
    }
}

fn parse_db_date(value: &str) -> Result<NaiveDate, LeaveError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(other)
}

async fn subtract_pending_in_tx(
    tx: &mut MySqlTransaction<'_>,
    owner_id: i64,
    employee_id: i64,
    leave_type_id: i64,
    allocations: &[LeaveDayAllocation],
) -> Result<(), LeaveError> {
    for allocation in allocations {
        let result = sqlx::query(
            "UPDATE hr_leave_balances \
             SET pending_days = GREATEST(pending_days - ?, 0), updated_at = NOW() \
             WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? AND year = ?",
        )
        .bind(float_decimal(allocation.days))
        .bind(owner_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(allocation.year)
        .execute(&mut **tx)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveBalanceNotFound);
        }
    }
    Ok(())
}

#[async_trait]
impl LeaveRepository for SqlxLeaveRepository {
    async fn list_leave_types(
        &self,
        owner_id: i64,
        params: &ListLeaveTypesParams,
    ) -> Result<(Vec<LeaveTypeRecord>, i64), LeaveError> {
        let total_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_leave_types \
             WHERE business_id = ? AND is_active = TRUE",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;

        let query = format!(
            "SELECT {LEAVE_TYPE_COLUMNS} FROM hr_leave_types \
             WHERE business_id = ? AND is_active = TRUE \
             ORDER BY name ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut types = Vec::with_capacity(rows.len());
        for row in &rows {
            types.push(leave_type_from_row(row)?);
        }
        Ok((types, total))
    }

    async fn get_leave_type(
        &self,
        owner_id: i64,
        leave_type_id: i64,
    ) -> Result<LeaveTypeRecord, LeaveError> {
        let query = format!(
            "SELECT {LEAVE_TYPE_COLUMNS} FROM hr_leave_types \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(leave_type_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(LeaveError::LeaveTypeNotFound);
        };
        leave_type_from_row(&row)
    }

    async fn create_leave_type(
        &self,
        owner_id: i64,
        leave_type: &LeaveTypeRecord,
    ) -> Result<LeaveTypeRecord, LeaveError> {
        let result = sqlx::query(
            "INSERT INTO hr_leave_types \
               (owner_id, business_id, name, is_paid, requires_approval, accrual_rule, \
                accrual_amount, max_carryover_days, min_notice_days, \
                requires_documentation_after_days, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(&leave_type.name)
        .bind(leave_type.is_paid)
        .bind(leave_type.requires_approval)
        .bind(optional_text(&leave_type.accrual_rule))
        .bind(nullable_float_decimal(leave_type.accrual_amount))
        .bind(leave_type.max_carryover_days)
        .bind(leave_type.min_notice_days)
        .bind(if leave_type.requires_documentation_after_days == 0 {
            None
        } else {
            Some(leave_type.requires_documentation_after_days)
        })
        .bind(leave_type.is_active)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let id = result.last_insert_id() as i64;
        let mut created = leave_type.clone();
        created.id = id;
        created.owner_id = owner_id;
        created.business_id = owner_id;
        Ok(created)
    }

    async fn update_leave_type(
        &self,
        owner_id: i64,
        leave_type: &LeaveTypeRecord,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_types \
             SET name = ?, is_paid = ?, requires_approval = ?, accrual_rule = ?, \
                 accrual_amount = ?, max_carryover_days = ?, min_notice_days = ?, \
                 requires_documentation_after_days = ?, is_active = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&leave_type.name)
        .bind(leave_type.is_paid)
        .bind(leave_type.requires_approval)
        .bind(optional_text(&leave_type.accrual_rule))
        .bind(nullable_float_decimal(leave_type.accrual_amount))
        .bind(leave_type.max_carryover_days)
        .bind(leave_type.min_notice_days)
        .bind(if leave_type.requires_documentation_after_days == 0 {
            None
        } else {
            Some(leave_type.requires_documentation_after_days)
        })
        .bind(leave_type.is_active)
        .bind(leave_type.id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() > 0 {
            return Ok(());
        }
        self.get_leave_type(owner_id, leave_type.id).await?;
        Ok(())
    }

    async fn update_leave_type_patch(
        &self,
        owner_id: i64,
        leave_type_id: i64,
        patch: &LeaveTypePatch,
    ) -> Result<(), LeaveError> {
        let accrual_amount = patch.accrual_amount.map(|value| format!("{value:.2}"));
        let result = sqlx::query(
            "UPDATE hr_leave_types \
             SET name = COALESCE(?, name), \
                 is_paid = COALESCE(?, is_paid), \
                 requires_approval = COALESCE(?, requires_approval), \
                 accrual_rule = COALESCE(?, accrual_rule), \
                 accrual_amount = COALESCE(?, accrual_amount), \
                 max_carryover_days = COALESCE(?, max_carryover_days), \
                 min_notice_days = COALESCE(?, min_notice_days), \
                 requires_documentation_after_days = COALESCE(?, requires_documentation_after_days), \
                 is_active = COALESCE(?, is_active), \
                 updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(patch.name.as_deref())
        .bind(patch.is_paid)
        .bind(patch.requires_approval)
        .bind(patch.accrual_rule.as_deref())
        .bind(accrual_amount)
        .bind(patch.max_carryover_days)
        .bind(patch.min_notice_days)
        .bind(patch.requires_documentation_after_days)
        .bind(patch.is_active)
        .bind(leave_type_id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() > 0 {
            return Ok(());
        }
        self.get_leave_type(owner_id, leave_type_id).await?;
        Ok(())
    }

    async fn list_all_active_leave_types_for_owner(
        &self,
        owner_id: i64,
    ) -> Result<Vec<LeaveTypeRecord>, LeaveError> {
        let query = format!(
            "SELECT {LEAVE_TYPE_COLUMNS} FROM hr_leave_types \
             WHERE business_id = ? AND is_active = TRUE LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut types = Vec::with_capacity(rows.len());
        for row in &rows {
            types.push(leave_type_from_row(row)?);
        }
        Ok(types)
    }

    async fn list_distinct_owner_ids(&self) -> Result<Vec<i64>, LeaveError> {
        let rows = sqlx::query(
            "SELECT DISTINCT CAST(business_id AS SIGNED) FROM hr_leave_types \
             WHERE is_active = TRUE LIMIT 5000",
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

    async fn list_leave_requests(
        &self,
        owner_id: i64,
        params: &ListLeaveRequestsParams,
    ) -> Result<(Vec<LeaveRequestRecord>, i64), LeaveError> {
        let from_date = parse_optional_date_arg(&params.from_date)?;
        let to_date = parse_optional_date_arg(&params.to_date)?;
        let employee_id = nullable_id(params.employee_id);
        let status = optional_text(&params.status);

        let query = format!(
            "SELECT {LEAVE_REQUEST_COLUMNS}, {EMPLOYEE_NAME_COLUMN} AS employee_name \
             FROM hr_leave_requests AS lr \
             LEFT JOIN hr_employees AS employee \
               ON employee.id = lr.employee_id AND employee.business_id = lr.business_id \
             WHERE lr.business_id = ? \
               AND (? IS NULL OR lr.employee_id = ?) \
               AND (? IS NULL OR lr.status = ?) \
               AND (? IS NULL OR lr.end_date >= ?) \
               AND (? IS NULL OR lr.start_date <= ?) \
             ORDER BY lr.created_at DESC, lr.id DESC \
             LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(employee_id)
            .bind(employee_id)
            .bind(status)
            .bind(status)
            .bind(from_date)
            .bind(from_date)
            .bind(to_date)
            .bind(to_date)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in &rows {
            requests.push(leave_request_from_row(row, Some(14))?);
        }
        if let Some(total) = total_from_page(rows.len(), params.limit, params.offset) {
            return Ok((requests, total));
        }

        let total_row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_leave_requests \
             WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND (? IS NULL OR status = ?) \
               AND (? IS NULL OR end_date >= ?) \
               AND (? IS NULL OR start_date <= ?)",
        )
        .bind(owner_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(status)
        .bind(status)
        .bind(from_date)
        .bind(from_date)
        .bind(to_date)
        .bind(to_date)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(other)?;
        Ok((requests, total))
    }

    async fn get_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
    ) -> Result<LeaveRequestRecord, LeaveError> {
        let query = format!(
            "SELECT {LEAVE_REQUEST_COLUMNS} FROM hr_leave_requests AS lr \
             WHERE lr.business_id = ? AND lr.id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(request_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(LeaveError::LeaveRequestNotFound);
        };
        leave_request_from_row(&row, None)
    }

    async fn create_leave_request(
        &self,
        owner_id: i64,
        request: &LeaveRequestRecord,
    ) -> Result<LeaveRequestRecord, LeaveError> {
        let start_date = parse_db_date(&request.start_date)?;
        let end_date = parse_db_date(&request.end_date)?;
        let result = sqlx::query(
            "INSERT INTO hr_leave_requests \
               (owner_id, business_id, employee_id, leave_type_id, start_date, end_date, \
                total_days, notes, status, current_approval_level) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(request.employee_id)
        .bind(request.leave_type_id)
        .bind(start_date)
        .bind(end_date)
        .bind(float_decimal(request.total_days))
        .bind(optional_text(&request.notes))
        .bind(&request.status)
        .bind(request.current_approval_level)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let id = result.last_insert_id() as i64;
        let mut created = request.clone();
        created.id = id;
        created.owner_id = owner_id;
        created.business_id = owner_id;
        Ok(created)
    }

    async fn create_leave_request_with_balance(
        &self,
        owner_id: i64,
        request: &LeaveRequestRecord,
        allocations: &[LeaveDayAllocation],
        future_years: &[i32],
    ) -> Result<LeaveRequestRecord, LeaveError> {
        let start_date = parse_db_date(&request.start_date)?;
        let end_date = parse_db_date(&request.end_date)?;
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<LeaveRequestRecord, LeaveError> = async {
            for &year in future_years {
                prepare_future_year(
                    &mut tx,
                    owner_id,
                    request.employee_id,
                    year,
                    Some(request.leave_type_id),
                )
                .await?;
            }

            for allocation in allocations {
                let query = format!(
                    "SELECT {LEAVE_BALANCE_COLUMNS} FROM hr_leave_balances AS lb \
                     WHERE lb.business_id = ? AND lb.employee_id = ? \
                       AND lb.leave_type_id = ? AND lb.year = ? FOR UPDATE"
                );
                let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                    .bind(owner_id)
                    .bind(request.employee_id)
                    .bind(request.leave_type_id)
                    .bind(allocation.year)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(other)?;
                let Some(row) = row else {
                    return Err(LeaveError::Balance(LeaveBalanceError::not_found(
                        allocation.year,
                        allocation.days,
                    )));
                };
                let balance = leave_balance_from_row(&row, None)?;
                let remaining = balance.entitled_days - balance.used_days - balance.pending_days;
                if remaining < allocation.days {
                    return Err(LeaveError::Balance(LeaveBalanceError::insufficient(
                        allocation.year,
                        balance.entitled_days,
                        remaining,
                        allocation.days,
                    )));
                }
            }

            let overlap_query = format!(
                "SELECT {LEAVE_REQUEST_COLUMNS} FROM hr_leave_requests AS lr \
                 WHERE lr.business_id = ? AND lr.employee_id = ? \
                   AND lr.status IN ('pending', 'approved') \
                   AND lr.start_date <= ? AND lr.end_date >= ? LIMIT 500"
            );
            let overlapping = sqlx::query(sqlx::AssertSqlSafe(overlap_query.as_str()))
                .bind(owner_id)
                .bind(request.employee_id)
                .bind(end_date)
                .bind(start_date)
                .fetch_all(&mut *tx)
                .await
                .map_err(other)?;
            if !overlapping.is_empty() {
                return Err(LeaveError::LeaveConflict);
            }

            let result = sqlx::query(
                "INSERT INTO hr_leave_requests \
                   (owner_id, business_id, employee_id, leave_type_id, start_date, end_date, \
                    total_days, notes, status, current_approval_level) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(owner_id)
            .bind(owner_id)
            .bind(request.employee_id)
            .bind(request.leave_type_id)
            .bind(start_date)
            .bind(end_date)
            .bind(float_decimal(request.total_days))
            .bind(optional_text(&request.notes))
            .bind(&request.status)
            .bind(request.current_approval_level)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            let request_id = result.last_insert_id() as i64;

            for allocation in allocations {
                let result = sqlx::query(
                    "UPDATE hr_leave_balances \
                     SET pending_days = pending_days + ?, updated_at = NOW() \
                     WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? \
                       AND year = ?",
                )
                .bind(float_decimal(allocation.days))
                .bind(owner_id)
                .bind(request.employee_id)
                .bind(request.leave_type_id)
                .bind(allocation.year)
                .execute(&mut *tx)
                .await
                .map_err(other)?;
                if result.rows_affected() == 0 {
                    return Err(LeaveError::LeaveBalanceNotFound);
                }
            }

            let mut created = request.clone();
            created.id = request_id;
            created.owner_id = owner_id;
            created.business_id = owner_id;
            Ok(created)
        }
        .await;
        match outcome {
            Ok(created) => {
                tx.commit().await.map_err(other)?;
                Ok(created)
            }
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn approve_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_requests \
             SET status = 'approved', updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(request_id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveRequestNotPending);
        }
        Ok(())
    }

    async fn approve_leave_request_with_allocations(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
    ) -> Result<(), LeaveError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), LeaveError> = async {
            let result = sqlx::query(
                "UPDATE hr_leave_requests \
                 SET status = 'approved', updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status = 'pending'",
            )
            .bind(request_id)
            .bind(owner_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(LeaveError::LeaveRequestNotPending);
            }
            for allocation in allocations {
                let result = sqlx::query(
                    "UPDATE hr_leave_balances \
                     SET used_days = used_days + ?, \
                         pending_days = GREATEST(pending_days - ?, 0), updated_at = NOW() \
                     WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? \
                       AND year = ?",
                )
                .bind(float_decimal(allocation.days))
                .bind(float_decimal(allocation.days))
                .bind(owner_id)
                .bind(employee_id)
                .bind(leave_type_id)
                .bind(allocation.year)
                .execute(&mut *tx)
                .await
                .map_err(other)?;
                if result.rows_affected() == 0 {
                    return Err(LeaveError::LeaveBalanceNotFound);
                }
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(other),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn advance_leave_approval_level(
        &self,
        owner_id: i64,
        request_id: i64,
        current_level: i32,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_requests \
             SET current_approval_level = current_approval_level + 1, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending' \
               AND current_approval_level = ?",
        )
        .bind(request_id)
        .bind(owner_id)
        .bind(current_level)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveRequestNotPending);
        }
        Ok(())
    }

    async fn reject_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
        reason: &str,
    ) -> Result<bool, LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_requests \
             SET status = 'rejected', rejection_reason = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(optional_text(reason))
        .bind(request_id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(result.rows_affected() > 0)
    }

    async fn reject_leave_request_with_balance(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
        reason: &str,
    ) -> Result<(), LeaveError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), LeaveError> = async {
            let result = sqlx::query(
                "UPDATE hr_leave_requests \
                 SET status = 'rejected', rejection_reason = ?, updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status = 'pending'",
            )
            .bind(optional_text(reason))
            .bind(request_id)
            .bind(owner_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(LeaveError::LeaveRequestNotPending);
            }
            subtract_pending_in_tx(&mut tx, owner_id, employee_id, leave_type_id, allocations).await
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(other),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn cancel_leave_request(
        &self,
        owner_id: i64,
        request_id: i64,
    ) -> Result<bool, LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_requests \
             SET status = 'canceled', updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending'",
        )
        .bind(request_id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(result.rows_affected() > 0)
    }

    async fn cancel_leave_request_with_balance(
        &self,
        owner_id: i64,
        request_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        allocations: &[LeaveDayAllocation],
    ) -> Result<(), LeaveError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let outcome: Result<(), LeaveError> = async {
            let result = sqlx::query(
                "UPDATE hr_leave_requests \
                 SET status = 'canceled', updated_at = NOW() \
                 WHERE id = ? AND business_id = ? AND status = 'pending'",
            )
            .bind(request_id)
            .bind(owner_id)
            .execute(&mut *tx)
            .await
            .map_err(other)?;
            if result.rows_affected() == 0 {
                return Err(LeaveError::LeaveRequestNotPending);
            }
            subtract_pending_in_tx(&mut tx, owner_id, employee_id, leave_type_id, allocations).await
        }
        .await;
        match outcome {
            Ok(()) => tx.commit().await.map_err(other),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    async fn list_overlapping_leave_requests(
        &self,
        owner_id: i64,
        employee_id: i64,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError> {
        let start_date = parse_db_date(start_date)?;
        let end_date = parse_db_date(end_date)?;
        let query = format!(
            "SELECT {LEAVE_REQUEST_COLUMNS} FROM hr_leave_requests AS lr \
             WHERE lr.business_id = ? AND lr.employee_id = ? \
               AND lr.status IN ('pending', 'approved') \
               AND lr.start_date <= ? AND lr.end_date >= ? LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(employee_id)
            .bind(end_date)
            .bind(start_date)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in &rows {
            requests.push(leave_request_from_row(row, None)?);
        }
        Ok(requests)
    }

    async fn list_leave_calendar(
        &self,
        business_id: i64,
        location_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<LeaveRequestRecord>, LeaveError> {
        if location_id < 0 {
            return Err(LeaveError::InvalidCalendarLocation);
        }
        let date_from = parse_db_date(date_from)?;
        let date_to = parse_db_date(date_to)?;
        if date_to < date_from {
            return Err(LeaveError::InvalidDateRange);
        }
        let location = nullable_id(location_id);
        let query = format!(
            "SELECT {LEAVE_REQUEST_COLUMNS}, {EMPLOYEE_NAME_COLUMN} AS employee_name \
             FROM hr_leave_requests AS lr \
             LEFT JOIN hr_employees AS employee \
               ON employee.id = lr.employee_id AND employee.business_id = lr.business_id \
             WHERE lr.business_id = ? AND lr.status IN ('approved', 'pending') \
               AND lr.start_date <= ? AND lr.end_date >= ? \
               AND (? IS NULL OR employee.location_id = ?) \
             ORDER BY lr.start_date ASC LIMIT 1000"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(date_to)
            .bind(date_from)
            .bind(location)
            .bind(location)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut requests = Vec::with_capacity(rows.len());
        for row in &rows {
            requests.push(leave_request_from_row(row, Some(14))?);
        }
        Ok(requests)
    }

    async fn list_leave_balances(
        &self,
        owner_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<Vec<LeaveBalanceRecord>, LeaveError> {
        let employee = nullable_id(employee_id);
        let query = format!(
            "SELECT {LEAVE_BALANCE_COLUMNS}, {EMPLOYEE_NAME_COLUMN} AS employee_name \
             FROM hr_leave_balances AS lb \
             LEFT JOIN hr_employees AS employee \
               ON employee.id = lb.employee_id AND employee.business_id = lb.business_id \
             WHERE lb.business_id = ? \
               AND (? IS NULL OR lb.employee_id = ?) \
               AND lb.year = ? \
             ORDER BY lb.leave_type_id ASC, lb.employee_id ASC, lb.id ASC \
             LIMIT {MAX_LISTED_LEAVE_BALANCES}"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(employee)
            .bind(employee)
            .bind(year)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut balances = Vec::with_capacity(rows.len());
        for row in &rows {
            balances.push(leave_balance_from_row(row, Some(12))?);
        }
        Ok(balances)
    }

    async fn count_leave_balances(
        &self,
        owner_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<i64, LeaveError> {
        let employee = nullable_id(employee_id);
        let row = sqlx::query(
            "SELECT COUNT(*) AS total FROM hr_leave_balances \
             WHERE business_id = ? \
               AND (? IS NULL OR employee_id = ?) \
               AND year = ?",
        )
        .bind(owner_id)
        .bind(employee)
        .bind(employee)
        .bind(year)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn get_leave_balance(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
    ) -> Result<LeaveBalanceRecord, LeaveError> {
        let query = format!(
            "SELECT {LEAVE_BALANCE_COLUMNS} FROM hr_leave_balances AS lb \
             WHERE lb.business_id = ? AND lb.employee_id = ? \
               AND lb.leave_type_id = ? AND lb.year = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(owner_id)
            .bind(employee_id)
            .bind(leave_type_id)
            .bind(year)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Ok(LeaveBalanceRecord {
                owner_id,
                business_id: owner_id,
                employee_id,
                leave_type_id,
                year,
                ..Default::default()
            });
        };
        leave_balance_from_row(&row, None)
    }

    async fn upsert_leave_balance(
        &self,
        owner_id: i64,
        balance: &LeaveBalanceRecord,
    ) -> Result<(), LeaveError> {
        sqlx::query(
            "INSERT INTO hr_leave_balances \
               (owner_id, business_id, employee_id, leave_type_id, year, entitled_days, \
                used_days, pending_days, last_accrual_month) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               entitled_days = VALUES(entitled_days), used_days = VALUES(used_days), \
               pending_days = VALUES(pending_days), \
               last_accrual_month = VALUES(last_accrual_month), updated_at = NOW()",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(balance.employee_id)
        .bind(balance.leave_type_id)
        .bind(balance.year)
        .bind(float_decimal(balance.entitled_days))
        .bind(float_decimal(balance.used_days))
        .bind(float_decimal(balance.pending_days))
        .bind(balance.last_accrual_month)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn add_to_used_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_balances \
             SET used_days = used_days + ?, \
                 pending_days = GREATEST(pending_days - ?, 0), updated_at = NOW() \
             WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? AND year = ?",
        )
        .bind(float_decimal(days))
        .bind(float_decimal(days))
        .bind(owner_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(year)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveBalanceNotFound);
        }
        Ok(())
    }

    async fn add_to_pending_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_balances \
             SET pending_days = pending_days + ?, updated_at = NOW() \
             WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? AND year = ?",
        )
        .bind(float_decimal(days))
        .bind(owner_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(year)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveBalanceNotFound);
        }
        Ok(())
    }

    async fn subtract_pending_days(
        &self,
        owner_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
        days: f64,
    ) -> Result<(), LeaveError> {
        let result = sqlx::query(
            "UPDATE hr_leave_balances \
             SET pending_days = GREATEST(pending_days - ?, 0), updated_at = NOW() \
             WHERE business_id = ? AND employee_id = ? AND leave_type_id = ? AND year = ?",
        )
        .bind(float_decimal(days))
        .bind(owner_id)
        .bind(employee_id)
        .bind(leave_type_id)
        .bind(year)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(LeaveError::LeaveBalanceNotFound);
        }
        Ok(())
    }

    async fn prepare_future_balances(
        &self,
        business_id: i64,
        employee_id: i64,
        year: i32,
    ) -> Result<(), LeaveError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        prepare_future_year(&mut tx, business_id, employee_id, year, None).await?;
        tx.commit().await.map_err(other)
    }

    async fn seed_missing_leave_balances(
        &self,
        business_id: i64,
        employee_id: i64,
        leave_type_id: i64,
        year: i32,
    ) -> Result<i64, LeaveError> {
        let employee = nullable_id(employee_id);
        let leave_type = nullable_id(leave_type_id);
        // INSERT ... SELECT locks every row it reads, even when nothing is missing,
        // and this runs each time balances are viewed.
        let mut conn = self.pool.acquire().await.map_err(other)?;
        if !balances_missing(&mut conn, business_id, employee, leave_type, year).await? {
            return Ok(0);
        }
        drop(conn);
        // Requests adding the same balances take turns. This level lets the later ones see what
        // was added while they waited, and does not lock the gaps between the balances it reads.
        let mut tx = onion_platform::database::begin_read_committed(&self.pool)
            .await
            .map_err(other)?;
        lock_balance_employees(&mut tx, business_id, employee).await?;
        if !balances_missing(&mut tx, business_id, employee, leave_type, year).await? {
            return Ok(0);
        }
        let result = sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT IGNORE {LEAVE_BALANCE_SEED} {MISSING_LEAVE_BALANCES}"
        )))
        .bind(year)
        .bind(business_id)
        .bind(employee)
        .bind(employee)
        .bind(leave_type)
        .bind(leave_type)
        .bind(year)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        tx.commit().await.map_err(other)?;
        Ok(result.rows_affected() as i64)
    }

    async fn grant_accrued_days(
        &self,
        business_id: i64,
        employee_id: i64,
        leave_type: &LeaveTypeRecord,
        year: i32,
        month: i32,
    ) -> Result<(), LeaveError> {
        let monthly = leave_type.accrual_rule == ACCRUAL_RULE_MONTHLY;
        if leave_type.accrual_amount <= 0.0
            || !(monthly || leave_type.accrual_rule == ACCRUAL_RULE_ANNUAL)
        {
            return Ok(());
        }
        let mut query =
            QueryBuilder::new("UPDATE hr_leave_balances SET entitled_days = entitled_days + ");
        query.push_bind(float_decimal(leave_type.accrual_amount));
        if monthly {
            // MySQL sets columns left to right, so this still reads the old month. It is negative
            // for a balance prepared before its year began.
            query
                .push(" * (")
                .push_bind(month)
                .push(" - GREATEST(last_accrual_month, 0))");
        }
        query
            .push(", last_accrual_month = ")
            .push_bind(if monthly { month } else { 12 })
            .push(", updated_at = NOW() WHERE business_id = ")
            .push_bind(business_id)
            .push(" AND year = ")
            .push_bind(year)
            .push(" AND leave_type_id = ")
            .push_bind(leave_type.id)
            .push(" AND last_accrual_month < ")
            .push_bind(if monthly { month } else { 1 });
        if let Some(employee) = nullable_id(employee_id) {
            query.push(" AND employee_id = ").push_bind(employee);
        }
        let mut tx = onion_platform::database::begin_read_committed(&self.pool)
            .await
            .map_err(other)?;
        query.build().execute(&mut *tx).await.map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn apply_year_end_carryover(
        &self,
        owner_id: i64,
        previous_year: i32,
        current_year: i32,
    ) -> Result<(), LeaveError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        lock_balance_employees(&mut tx, owner_id, None).await?;
        // The unique key includes owner_id, which can differ across years.
        let ambiguous: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM ( \
                 SELECT lb.employee_id, lb.leave_type_id FROM hr_leave_balances AS lb \
                 JOIN hr_leave_types AS lt ON lt.business_id = lb.business_id AND lt.id = lb.leave_type_id \
                 WHERE lb.business_id = ? AND lb.year IN (?, ?) AND lt.is_active = TRUE \
                 GROUP BY lb.employee_id, lb.leave_type_id \
                 HAVING SUM(lb.year = ?) > 0 AND COUNT(*) > COUNT(DISTINCT lb.year) \
             ) AS duplicates",
        )
        .bind(owner_id)
        .bind(previous_year)
        .bind(current_year)
        .bind(previous_year)
        .fetch_one(&mut *tx)
        .await
        .map_err(other)?;
        if ambiguous > 0 {
            eprintln!(
                "Skipping carryover for {ambiguous} duplicate leave balance groups in business {owner_id} from {previous_year} to {current_year}"
            );
        }

        sqlx::query(
            "INSERT INTO hr_leave_balances (owner_id, business_id, employee_id, leave_type_id, year) \
             SELECT previous.business_id, previous.business_id, previous.employee_id, previous.leave_type_id, ? \
             FROM hr_leave_balances AS previous \
             JOIN hr_leave_types AS leave_type \
               ON leave_type.business_id = previous.business_id AND leave_type.id = previous.leave_type_id \
             WHERE previous.business_id = ? AND previous.year = ? AND leave_type.is_active = TRUE \
               AND NOT EXISTS (SELECT 1 FROM hr_leave_balances AS existing \
                    WHERE existing.business_id = previous.business_id AND existing.employee_id = previous.employee_id \
                      AND existing.leave_type_id = previous.leave_type_id AND existing.year = ?) \
             GROUP BY previous.business_id, previous.employee_id, previous.leave_type_id \
             HAVING COUNT(*) = 1",
        )
        .bind(current_year)
        .bind(owner_id)
        .bind(previous_year)
        .bind(current_year)
        .execute(&mut *tx)
        .await
        .map_err(other)?;

        // A legacy positive marker cannot tell us whether the allowance includes carryover.
        sqlx::query(
            "UPDATE hr_leave_balances AS lb \
             JOIN hr_leave_balances AS previous \
               ON previous.business_id = lb.business_id AND previous.employee_id = lb.employee_id \
              AND previous.leave_type_id = lb.leave_type_id AND previous.year = ? \
             JOIN hr_leave_types AS leave_type \
               ON leave_type.business_id = lb.business_id AND leave_type.id = lb.leave_type_id \
             LEFT JOIN hr_leave_balances AS extra \
               ON extra.business_id = lb.business_id AND extra.employee_id = lb.employee_id \
              AND extra.leave_type_id = lb.leave_type_id AND extra.year IN (previous.year, lb.year) \
              AND extra.id NOT IN (previous.id, lb.id) \
             SET lb.entitled_days = lb.entitled_days + LEAST(GREATEST(previous.entitled_days \
                 - previous.used_days - previous.pending_days, 0), \
                 GREATEST(COALESCE(leave_type.max_carryover_days, 0), 0)), \
                 lb.last_accrual_month = IF(lb.last_accrual_month = 0, -1, lb.last_accrual_month), \
                 lb.carryover_applied = TRUE, lb.updated_at = NOW() \
             WHERE lb.business_id = ? AND lb.year = ? AND leave_type.is_active = TRUE \
               AND extra.id IS NULL AND (lb.carryover_applied = FALSE OR \
                    (lb.carryover_applied IS NULL AND lb.last_accrual_month = 0))",
        )
        .bind(previous_year)
        .bind(owner_id)
        .bind(current_year)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        tx.commit().await.map_err(other)
    }

    async fn get_approval_chain(
        &self,
        owner_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainInfo>, LeaveError> {
        let chain_row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_approval_chains \
             WHERE business_id = ? AND request_type = ? LIMIT 1",
        )
        .bind(owner_id)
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
        .bind(owner_id)
        .bind(chain_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut levels = Vec::with_capacity(rows.len());
        for row in &rows {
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

    async fn get_employee_id_by_user_id(
        &self,
        owner_id: i64,
        user_id: i64,
    ) -> Result<i64, LeaveError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(owner_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(LeaveError::Other("employee not found".to_string()));
        };
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn has_permission(
        &self,
        owner_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, LeaveError> {
        let rows = sqlx::query(
            "SELECT CAST(r.permissions AS CHAR) \
             FROM hr_roles AS r \
             JOIN hr_employee_roles AS er \
               ON er.role_id = r.id AND er.business_id = r.business_id \
             WHERE er.business_id = ? AND er.employee_id = ?",
        )
        .bind(owner_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        for row in &rows {
            let raw = row
                .try_get::<Option<String>, _>(0)
                .map_err(other)?
                .unwrap_or_default();
            if grants_permission(&raw, permission_key) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn roles_with_permission(
        &self,
        owner_id: i64,
        permission_key: &str,
    ) -> Result<Vec<i64>, LeaveError> {
        let rows: Vec<(i64, Option<String>)> = sqlx::query_as(
            "SELECT CAST(id AS SIGNED), CAST(permissions AS CHAR) FROM hr_roles \
             WHERE business_id = ?",
        )
        .bind(owner_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        Ok(rows
            .into_iter()
            .filter(|(_, raw)| grants_permission(raw.as_deref().unwrap_or(""), permission_key))
            .map(|(id, _)| id)
            .collect())
    }

    async fn employees_with_roles(
        &self,
        owner_id: i64,
        employee_ids: &[i64],
        role_ids: &[i64],
    ) -> Result<HashSet<i64>, LeaveError> {
        if employee_ids.is_empty() || role_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let mut query = QueryBuilder::new(
            "SELECT DISTINCT CAST(employee_id AS SIGNED) FROM hr_employee_roles \
             WHERE business_id = ",
        );
        query.push_bind(owner_id).push(" AND employee_id IN (");
        let mut ids = query.separated(", ");
        for employee_id in employee_ids {
            ids.push_bind(*employee_id);
        }
        query.push(") AND role_id IN (");
        let mut ids = query.separated(", ");
        for role_id in role_ids {
            ids.push_bind(*role_id);
        }
        query.push(")");
        let holders: Vec<i64> = query
            .build_query_scalar()
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        Ok(holders.into_iter().collect())
    }

    async fn has_role(
        &self,
        owner_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<bool, LeaveError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM hr_employee_roles \
             WHERE business_id = ? AND employee_id = ? AND role_id = ?",
        )
        .bind(owner_id)
        .bind(employee_id)
        .bind(role_id)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        Ok(row.try_get::<i64, _>(0).map_err(other)? > 0)
    }

    async fn active_employees(
        &self,
        owner_id: i64,
        limit: i64,
    ) -> Result<Vec<EmployeeRef>, LeaveError> {
        let rows: Vec<(i64, Option<i64>)> = sqlx::query_as(
            "SELECT CAST(id AS SIGNED), CAST(user_id AS SIGNED) \
             FROM hr_employees WHERE business_id = ? AND status IN ('active', 'probation') \
             ORDER BY created_at DESC, id DESC LIMIT ?",
        )
        .bind(owner_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        Ok(rows
            .into_iter()
            .map(|(id, user_id)| EmployeeRef {
                id,
                user_id: user_id.unwrap_or(0),
            })
            .collect())
    }

    async fn employee_user_id(&self, owner_id: i64, employee_id: i64) -> Result<i64, LeaveError> {
        let row = sqlx::query(
            "SELECT CAST(user_id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND id = ? LIMIT 1",
        )
        .bind(owner_id)
        .bind(employee_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Err(LeaveError::Other("employee not found".to_string()));
        };
        Ok(row
            .try_get::<Option<i64>, _>(0)
            .map_err(other)?
            .unwrap_or(0))
    }
}

#[cfg(test)]
mod seed_tests;
