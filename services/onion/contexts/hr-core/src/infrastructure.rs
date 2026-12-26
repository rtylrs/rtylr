use async_trait::async_trait;
use chrono::NaiveDateTime;
use onion_platform::database::begin_read_committed;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::CoreRepository;
use crate::domain::{
    default_roles, ApprovalChainLevelRecord, ApprovalChainRecord, CoreError, DepartmentRecord,
    EmployeeRecord, HrConfigRecord, InviteRecord, ListEmployeesParams, LocationRecord, RoleRecord,
};

const EMPLOYEE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(user_id AS SIGNED), CAST(department_id AS SIGNED), \
    CAST(location_id AS SIGNED), CAST(work_schedule_id AS SIGNED), \
    first_name, last_name, email, phone, employment_type, status, \
    CAST(salary AS CHAR), CAST(hourly_rate AS CHAR), CAST(overtime_rate AS CHAR), \
    CAST(start_date AS CHAR), CAST(end_date AS CHAR), address, emergency_contact_name, \
    emergency_contact_phone, notes, \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

const DEPARTMENT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(location_id AS SIGNED), \
    CAST(parent_department_id AS SIGNED), name, \
    CAST(default_work_schedule_id AS SIGNED), \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

const LOCATION_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, slug, address, city, country, timezone, \
    CAST(latitude AS DOUBLE), CAST(longitude AS DOUBLE), CAST(is_default AS SIGNED), \
    CAST(is_active AS SIGNED), \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

const ROLE_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, description, CAST(permissions AS CHAR), \
    CAST(is_system AS SIGNED), \
    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at";

#[derive(Clone)]
pub struct SqlxCoreRepository {
    pool: MySqlPool,
}

impl SqlxCoreRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> CoreError {
    CoreError::Other(error.to_string())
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
    let fraction_text: String = fraction.chars().take(2).collect();
    let mut padded = fraction_text;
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

fn parse_decimal(raw: Option<String>) -> f64 {
    raw.filter(|value| !value.is_empty())
        .and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn cents_to_decimal(cents: i64) -> String {
    let negative = cents < 0;
    let absolute = cents.unsigned_abs();
    let value = format!("{}.{:02}", absolute / 100, absolute % 100);
    if negative {
        format!("-{value}")
    } else {
        value
    }
}

fn null_decimal(cents: i64) -> Option<String> {
    if cents == 0 {
        None
    } else {
        Some(cents_to_decimal(cents))
    }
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

fn optional_coordinate(value: f64) -> Option<f64> {
    if value == 0.0 {
        None
    } else {
        Some(value)
    }
}

fn parse_date(raw: Option<String>) -> Option<chrono::NaiveDate> {
    let text = raw?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

fn date_bind(value: Option<chrono::NaiveDate>) -> Option<String> {
    value.map(|date| date.format("%Y-%m-%d").to_string())
}

fn bool_from_row(row: &sqlx::mysql::MySqlRow, index: usize) -> Result<bool, CoreError> {
    Ok(row
        .try_get::<Option<i64>, _>(index)
        .map_err(other)?
        .unwrap_or(0)
        != 0)
}

fn employee_from_row(row: &sqlx::mysql::MySqlRow) -> Result<EmployeeRecord, CoreError> {
    Ok(EmployeeRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        user_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(other)?
            .unwrap_or(0),
        department_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0),
        location_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0),
        work_schedule_id: row
            .try_get::<Option<i64>, _>(6)
            .map_err(other)?
            .unwrap_or(0),
        first_name: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        last_name: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        email: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        phone: row
            .try_get::<Option<String>, _>(10)
            .map_err(other)?
            .unwrap_or_default(),
        employment_type: row
            .try_get::<Option<String>, _>(11)
            .map_err(other)?
            .unwrap_or_default(),
        status: row
            .try_get::<Option<String>, _>(12)
            .map_err(other)?
            .unwrap_or_default(),
        salary_cents: decimal_to_cents(
            &row.try_get::<Option<String>, _>(13)
                .map_err(other)?
                .unwrap_or_default(),
        ),
        hourly_rate_cents: decimal_to_cents(
            &row.try_get::<Option<String>, _>(14)
                .map_err(other)?
                .unwrap_or_default(),
        ),
        overtime_rate_cents: decimal_to_cents(
            &row.try_get::<Option<String>, _>(15)
                .map_err(other)?
                .unwrap_or_default(),
        ),
        start_date: parse_date(row.try_get::<Option<String>, _>(16).map_err(other)?),
        end_date: parse_date(row.try_get::<Option<String>, _>(17).map_err(other)?),
        address: row
            .try_get::<Option<String>, _>(18)
            .map_err(other)?
            .unwrap_or_default(),
        emergency_contact_name: row
            .try_get::<Option<String>, _>(19)
            .map_err(other)?
            .unwrap_or_default(),
        emergency_contact_phone: row
            .try_get::<Option<String>, _>(20)
            .map_err(other)?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>(21)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(22).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(23).map_err(other)?,
    })
}

fn department_from_row(row: &sqlx::mysql::MySqlRow) -> Result<DepartmentRecord, CoreError> {
    Ok(DepartmentRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        location_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(other)?
            .unwrap_or(0),
        parent_department_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(other)?
            .unwrap_or(0),
        name: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        default_work_schedule_id: row
            .try_get::<Option<i64>, _>(6)
            .map_err(other)?
            .unwrap_or(0),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(8).map_err(other)?,
    })
}

fn location_from_row(row: &sqlx::mysql::MySqlRow) -> Result<LocationRecord, CoreError> {
    Ok(LocationRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        slug: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        address: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        city: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        country: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        timezone: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        latitude: row
            .try_get::<Option<f64>, _>(9)
            .map_err(other)?
            .unwrap_or(0.0),
        longitude: row
            .try_get::<Option<f64>, _>(10)
            .map_err(other)?
            .unwrap_or(0.0),
        is_default: row
            .try_get::<Option<i64>, _>(11)
            .map_err(other)?
            .unwrap_or(0)
            != 0,
        is_active: row
            .try_get::<Option<i64>, _>(12)
            .map_err(other)?
            .unwrap_or(1)
            != 0,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(13).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(14).map_err(other)?,
    })
}

fn role_from_row(row: &sqlx::mysql::MySqlRow) -> Result<RoleRecord, CoreError> {
    Ok(RoleRecord {
        id: row.try_get::<i64, _>(0).map_err(other)?,
        owner_id: row.try_get::<i64, _>(1).map_err(other)?,
        business_id: row.try_get::<i64, _>(2).map_err(other)?,
        name: row
            .try_get::<Option<String>, _>(3)
            .map_err(other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(4)
            .map_err(other)?
            .unwrap_or_default(),
        permissions: row
            .try_get::<Option<String>, _>(5)
            .map_err(other)?
            .unwrap_or_default(),
        is_system: bool_from_row(row, 6)?,
        created_at: row.try_get::<Option<NaiveDateTime>, _>(7).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(8).map_err(other)?,
    })
}

async fn insert_employee(
    queryer: &mut sqlx::MySqlConnection,
    business_id: i64,
    employee: &EmployeeRecord,
) -> Result<i64, CoreError> {
    let result = sqlx::query(
        "INSERT INTO hr_employees \
         (owner_id, business_id, user_id, department_id, location_id, work_schedule_id, \
          first_name, last_name, email, phone, employment_type, status, \
          salary, hourly_rate, overtime_rate, start_date, end_date, \
          address, emergency_contact_name, emergency_contact_phone, notes) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(business_id)
    .bind(business_id)
    .bind(optional_id(employee.user_id))
    .bind(optional_id(employee.department_id))
    .bind(optional_id(employee.location_id))
    .bind(optional_id(employee.work_schedule_id))
    .bind(&employee.first_name)
    .bind(&employee.last_name)
    .bind(&employee.email)
    .bind(optional_text(&employee.phone))
    .bind(&employee.employment_type)
    .bind(&employee.status)
    .bind(null_decimal(employee.salary_cents))
    .bind(null_decimal(employee.hourly_rate_cents))
    .bind(null_decimal(employee.overtime_rate_cents))
    .bind(date_bind(employee.start_date))
    .bind(date_bind(employee.end_date))
    .bind(optional_text(&employee.address))
    .bind(optional_text(&employee.emergency_contact_name))
    .bind(optional_text(&employee.emergency_contact_phone))
    .bind(optional_text(&employee.notes))
    .execute(&mut *queryer)
    .await
    .map_err(|error| match &error {
        sqlx::Error::Database(database) if database.is_unique_violation() => {
            CoreError::UserAlreadyLinked
        }
        _ => other(error),
    })?;
    Ok(result.last_insert_id() as i64)
}

#[async_trait]
impl CoreRepository for SqlxCoreRepository {
    async fn list_employees(
        &self,
        business_id: i64,
        params: &ListEmployeesParams,
    ) -> Result<(Vec<EmployeeRecord>, i64), CoreError> {
        let department_id = params.department_id;
        let location_id = params.location_id;
        let status = params.status.as_deref();
        let count_row = sqlx::query(
            "SELECT COUNT(*) FROM hr_employees WHERE business_id = ? \
             AND (? IS NULL OR department_id = ?) \
             AND (? IS NULL OR location_id = ?) \
             AND (? IS NULL OR status = ?)",
        )
        .bind(business_id)
        .bind(department_id)
        .bind(department_id)
        .bind(location_id)
        .bind(location_id)
        .bind(status)
        .bind(status)
        .fetch_one(&self.pool)
        .await
        .map_err(other)?;
        let total = count_row.try_get::<i64, _>(0).map_err(other)?;
        let query = format!(
            "SELECT {EMPLOYEE_COLUMNS} FROM hr_employees WHERE business_id = ? \
             AND (? IS NULL OR department_id = ?) \
             AND (? IS NULL OR location_id = ?) \
             AND (? IS NULL OR status = ?) \
             ORDER BY created_at DESC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(department_id)
            .bind(department_id)
            .bind(location_id)
            .bind(location_id)
            .bind(status)
            .bind(status)
            .bind(params.limit)
            .bind(params.offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut employees = Vec::with_capacity(rows.len());
        for row in &rows {
            employees.push(employee_from_row(row)?);
        }
        Ok((employees, total))
    }

    async fn get_employee(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<EmployeeRecord, CoreError> {
        let query =
            format!("SELECT {EMPLOYEE_COLUMNS} FROM hr_employees WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(employee_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?
            .ok_or(CoreError::EmployeeNotFound)?;
        employee_from_row(&row)
    }

    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, CoreError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?
        .ok_or(CoreError::EmployeeNotFound)?;
        row.try_get::<i64, _>(0).map_err(other)
    }

    async fn is_business_owner(&self, user_id: i64) -> Result<bool, CoreError> {
        if user_id <= 0 {
            return Ok(false);
        }
        let row =
            sqlx::query("SELECT COUNT(*) FROM businesses WHERE owner_id = ? AND is_active = TRUE")
                .bind(user_id)
                .fetch_one(&self.pool)
                .await
                .map_err(other)?;
        Ok(row.try_get::<i64, _>(0).map_err(other)? > 0)
    }

    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, CoreError> {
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
            if let Ok(permissions) =
                serde_json::from_str::<std::collections::HashMap<String, bool>>(&raw)
            {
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
    ) -> Result<bool, CoreError> {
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

    async fn list_active_leave_type_ids(&self, business_id: i64) -> Result<Vec<i64>, CoreError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_leave_types \
             WHERE business_id = ? AND is_active = TRUE ORDER BY id",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut ids = Vec::with_capacity(rows.len());
        for row in rows {
            ids.push(row.try_get::<i64, _>(0).map_err(other)?);
        }
        Ok(ids)
    }

    async fn create_employee_with_balances(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
        leave_type_ids: &[i64],
    ) -> Result<EmployeeRecord, CoreError> {
        let mut tx = begin_read_committed(&self.pool).await.map_err(other)?;
        let employee_id = match insert_employee(&mut *tx, business_id, employee).await {
            Ok(id) => id,
            Err(error) => {
                let _ = tx.rollback().await;
                return Err(error);
            }
        };
        let current_year = chrono::Datelike::year(&chrono::Utc::now());
        if !leave_type_ids.is_empty() {
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO hr_leave_balances \
                 (owner_id, business_id, employee_id, leave_type_id, year) ",
            );
            insert.push_values(leave_type_ids, |mut row, leave_type_id| {
                row.push_bind(business_id)
                    .push_bind(business_id)
                    .push_bind(employee_id)
                    .push_bind(leave_type_id)
                    .push_bind(current_year);
            });
            if let Err(error) = insert.build().execute(&mut *tx).await {
                let _ = tx.rollback().await;
                return Err(other(error));
            }
        }
        if let Err(error) =
            assign_default_employee_role_query(&mut *tx, business_id, employee_id).await
        {
            let _ = tx.rollback().await;
            return Err(error);
        }
        tx.commit().await.map_err(other)?;
        let mut created = employee.clone();
        created.id = employee_id;
        created.owner_id = business_id;
        created.business_id = business_id;
        Ok(created)
    }

    async fn create_employee(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError> {
        let mut connection = self.pool.acquire().await.map_err(other)?;
        let employee_id = insert_employee(&mut connection, business_id, employee).await?;
        let mut created = employee.clone();
        created.id = employee_id;
        created.owner_id = business_id;
        created.business_id = business_id;
        Ok(created)
    }

    async fn update_employee(
        &self,
        business_id: i64,
        employee: &EmployeeRecord,
    ) -> Result<EmployeeRecord, CoreError> {
        let result = sqlx::query(
            "UPDATE hr_employees SET user_id = ?, department_id = ?, location_id = ?, \
             work_schedule_id = ?, first_name = ?, last_name = ?, email = ?, phone = ?, \
             employment_type = ?, status = ?, salary = ?, hourly_rate = ?, \
             overtime_rate = ?, start_date = ?, end_date = ?, address = ?, \
             emergency_contact_name = ?, emergency_contact_phone = ?, notes = ?, \
             updated_at = NOW() WHERE id = ? AND business_id = ?",
        )
        .bind(optional_id(employee.user_id))
        .bind(optional_id(employee.department_id))
        .bind(optional_id(employee.location_id))
        .bind(optional_id(employee.work_schedule_id))
        .bind(&employee.first_name)
        .bind(&employee.last_name)
        .bind(&employee.email)
        .bind(optional_text(&employee.phone))
        .bind(&employee.employment_type)
        .bind(&employee.status)
        .bind(null_decimal(employee.salary_cents))
        .bind(null_decimal(employee.hourly_rate_cents))
        .bind(null_decimal(employee.overtime_rate_cents))
        .bind(date_bind(employee.start_date))
        .bind(date_bind(employee.end_date))
        .bind(optional_text(&employee.address))
        .bind(optional_text(&employee.emergency_contact_name))
        .bind(optional_text(&employee.emergency_contact_phone))
        .bind(optional_text(&employee.notes))
        .bind(employee.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(database) if database.is_unique_violation() => {
                CoreError::UserAlreadyLinked
            }
            _ => other(error),
        })?;
        if result.rows_affected() == 0 {
            let _ = self.get_employee(business_id, employee.id).await?;
        }
        let mut updated = employee.clone();
        updated.owner_id = business_id;
        updated.business_id = business_id;
        Ok(updated)
    }

    async fn deactivate_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        end_date: chrono::NaiveDate,
    ) -> Result<(), CoreError> {
        let result = sqlx::query(
            "UPDATE hr_employees SET status = 'terminated', end_date = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(Some(end_date.format("%Y-%m-%d").to_string()))
        .bind(employee_id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            return Err(CoreError::EmployeeNotFound);
        }
        Ok(())
    }

    async fn revoke_access_for_terminated(&self, business_id: i64, user_id: i64) {
        if business_id <= 0 || user_id <= 0 {
            return;
        }
        let Ok(mut tx) = self.pool.begin().await else {
            return;
        };
        let mut changed = 0u64;
        for query in [
            "UPDATE authorization_business_members SET status = 'revoked', \
             authorization_version = authorization_version + 1, updated_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status <> 'revoked'",
            "UPDATE authorization_license_assignments SET status = 'revoked', revoked_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
            "UPDATE authorization_role_assignments SET status = 'revoked', revoked_at = NOW() \
             WHERE business_id = ? AND user_id = ? AND status IN ('pending', 'active')",
        ] {
            match sqlx::query(query)
                .bind(business_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
            {
                Ok(result) => changed += result.rows_affected(),
                Err(_) => {
                    let _ = tx.rollback().await;
                    return;
                }
            }
        }
        let _ = sqlx::query(
            "UPDATE invite_tokens SET expires_at = NOW() - INTERVAL 1 DAY \
             WHERE business_id = ? AND user_id = ? AND used_at IS NULL AND expires_at > NOW()",
        )
        .bind(business_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await;
        if changed > 0 {
            let _ = sqlx::query(
                "INSERT INTO authorization_audit_events \
                 (business_id, target_user_id, action, reason, source_client) \
                 VALUES (?, ?, 'member.authorization.revoked.termination', \
                         'HR employee terminated', 'app')",
            )
            .bind(business_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await;
        }
        let _ = tx.commit().await;
    }

    async fn seed_default_roles(&self, business_id: i64) -> Result<(), CoreError> {
        let roles = default_roles();
        // Every new employee gets here. Adding roles that exist still locks the end of the table.
        let existing: Vec<String> =
            sqlx::query_scalar("SELECT name FROM hr_roles WHERE owner_id = ?")
                .bind(business_id)
                .fetch_all(&self.pool)
                .await
                .map_err(other)?;
        if roles.iter().all(|role| existing.contains(&role.name)) {
            return Ok(());
        }
        let mut insert = QueryBuilder::<MySql>::new(
            "INSERT IGNORE INTO hr_roles \
             (owner_id, business_id, name, description, permissions, is_system) ",
        );
        insert.push_values(roles, |mut row, role| {
            row.push_bind(business_id)
                .push_bind(business_id)
                .push_bind(role.name)
                .push_bind(Some(role.description).filter(|text| !text.is_empty()))
                .push_bind(role.permissions)
                .push_bind(role.is_system);
        });
        insert.build().execute(&self.pool).await.map_err(other)?;
        Ok(())
    }

    async fn assign_default_employee_role(
        &self,
        business_id: i64,
        employee_id: i64,
    ) -> Result<(), CoreError> {
        let mut connection = self.pool.acquire().await.map_err(other)?;
        assign_default_employee_role_query(&mut connection, business_id, employee_id).await
    }

    async fn create_invite_token(
        &self,
        business_id: i64,
        employee_id: i64,
        expires_at: NaiveDateTime,
    ) -> Result<String, CoreError> {
        let token = uuid::Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO hr_employee_invites \
             (owner_id, business_id, employee_id, token, expires_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(employee_id)
        .bind(&token)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(token)
    }

    async fn get_invite_by_token(&self, token: &str) -> Result<InviteRecord, CoreError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), \
                    token, CAST(expires_at AS DATETIME) AS expires_at, CAST(consumed_at AS DATETIME) AS consumed_at, CAST(created_at AS DATETIME) AS created_at \
             FROM hr_employee_invites \
             WHERE token = ? AND consumed_at IS NULL",
        )
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?
        .ok_or(CoreError::InviteTokenInvalid)?;
        Ok(InviteRecord {
            id: row.try_get::<i64, _>(0).map_err(other)?,
            owner_id: row.try_get::<i64, _>(1).map_err(other)?,
            business_id: row.try_get::<i64, _>(2).map_err(other)?,
            employee_id: row.try_get::<i64, _>(3).map_err(other)?,
            token: row
                .try_get::<Option<String>, _>(4)
                .map_err(other)?
                .unwrap_or_default(),
            expires_at: row.try_get::<Option<NaiveDateTime>, _>(5).map_err(other)?,
        })
    }

    async fn get_account_email(&self, user_id: i64) -> Result<String, CoreError> {
        let row = sqlx::query("SELECT email FROM users WHERE id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        let Some(row) = row else {
            return Err(CoreError::InviteRecipientMismatch);
        };
        Ok(row
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default())
    }

    async fn accept_invite(
        &self,
        business_id: i64,
        employee_id: i64,
        user_id: i64,
        token: &str,
    ) -> Result<(), CoreError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let consumed = sqlx::query(
            "UPDATE hr_employee_invites SET consumed_at = NOW(), updated_at = NOW() \
             WHERE token = ? AND consumed_at IS NULL",
        )
        .bind(token)
        .execute(&mut *tx)
        .await
        .map_err(other)?;
        if consumed.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Err(CoreError::InviteTokenInvalid);
        }
        let linked = match sqlx::query(
            "UPDATE hr_employees SET user_id = ?, status = 'active', updated_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'invited'",
        )
        .bind(user_id)
        .bind(employee_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await
        {
            Ok(result) => result,
            Err(error) => {
                let _ = tx.rollback().await;
                return Err(match &error {
                    sqlx::Error::Database(database) if database.is_unique_violation() => {
                        CoreError::UserAlreadyLinked
                    }
                    _ => other(error),
                });
            }
        };
        if linked.rows_affected() == 0 {
            let _ = tx.rollback().await;
            return Err(CoreError::EmployeeNotFound);
        }
        tx.commit().await.map_err(other)?;
        Ok(())
    }

    async fn list_departments(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<Vec<DepartmentRecord>, CoreError> {
        let query = format!(
            "SELECT {DEPARTMENT_COLUMNS} FROM hr_departments \
             WHERE business_id = ? AND (? = 0 OR location_id = ?) \
             ORDER BY name ASC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(location_id)
            .bind(location_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut departments = Vec::with_capacity(rows.len());
        for row in &rows {
            departments.push(department_from_row(row)?);
        }
        Ok(departments)
    }

    async fn create_department(
        &self,
        business_id: i64,
        department: &DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError> {
        let result = sqlx::query(
            "INSERT INTO hr_departments \
             (owner_id, business_id, location_id, parent_department_id, name, \
              default_work_schedule_id) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(optional_id(department.location_id))
        .bind(optional_id(department.parent_department_id))
        .bind(&department.name)
        .bind(optional_id(department.default_work_schedule_id))
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = department.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn update_department(
        &self,
        business_id: i64,
        department: &DepartmentRecord,
    ) -> Result<DepartmentRecord, CoreError> {
        let result = sqlx::query(
            "UPDATE hr_departments SET location_id = ?, parent_department_id = ?, \
             name = ?, default_work_schedule_id = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(optional_id(department.location_id))
        .bind(optional_id(department.parent_department_id))
        .bind(&department.name)
        .bind(optional_id(department.default_work_schedule_id))
        .bind(department.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let query = format!(
                "SELECT {DEPARTMENT_COLUMNS} FROM hr_departments \
                 WHERE business_id = ? AND id = ?"
            );
            let exists = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
                .bind(business_id)
                .bind(department.id)
                .fetch_optional(&self.pool)
                .await
                .map_err(other)?;
            if exists.is_none() {
                return Err(CoreError::DepartmentNotFound);
            }
        }
        let mut updated = department.clone();
        updated.owner_id = business_id;
        updated.business_id = business_id;
        updated.created_at = None;
        updated.updated_at = None;
        Ok(updated)
    }

    async fn list_locations(&self, business_id: i64) -> Result<Vec<LocationRecord>, CoreError> {
        let query = format!(
            "SELECT {LOCATION_COLUMNS} FROM hr_locations \
             WHERE business_id = ? ORDER BY name ASC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut locations = Vec::with_capacity(rows.len());
        for row in &rows {
            locations.push(location_from_row(row)?);
        }
        Ok(locations)
    }

    async fn get_location(
        &self,
        business_id: i64,
        location_id: i64,
    ) -> Result<LocationRecord, CoreError> {
        let query = format!(
            "SELECT {LOCATION_COLUMNS} FROM hr_locations \
             WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(location_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?
            .ok_or(CoreError::LocationNotFound)?;
        location_from_row(&row)
    }

    async fn create_location(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<LocationRecord, CoreError> {
        let result = sqlx::query(
            "INSERT INTO hr_locations \
             (owner_id, business_id, name, slug, address, city, country, timezone, \
              latitude, longitude, is_default, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&location.name)
        .bind(optional_text(&location.slug))
        .bind(optional_text(&location.address))
        .bind(optional_text(&location.city))
        .bind(optional_text(&location.country))
        .bind(optional_text(&location.timezone))
        .bind(optional_coordinate(location.latitude))
        .bind(optional_coordinate(location.longitude))
        .bind(location.is_default)
        .bind(location.is_active)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = location.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn update_location(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<LocationRecord, CoreError> {
        let result = sqlx::query(
            "UPDATE hr_locations SET name = ?, address = ?, city = ?, country = ?, \
             timezone = ?, latitude = ?, longitude = ?, is_default = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&location.name)
        .bind(optional_text(&location.address))
        .bind(optional_text(&location.city))
        .bind(optional_text(&location.country))
        .bind(optional_text(&location.timezone))
        .bind(optional_coordinate(location.latitude))
        .bind(optional_coordinate(location.longitude))
        .bind(location.is_default)
        .bind(location.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_locations WHERE business_id = ? AND id = ?",
            )
            .bind(business_id)
            .bind(location.id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if exists.is_none() {
                return Err(CoreError::LocationNotFound);
            }
        }
        let mut updated = location.clone();
        updated.owner_id = business_id;
        updated.business_id = business_id;
        updated.created_at = None;
        updated.updated_at = None;
        Ok(updated)
    }

    async fn update_location_details(
        &self,
        business_id: i64,
        location: &LocationRecord,
    ) -> Result<(), CoreError> {
        let result = sqlx::query(
            "UPDATE hr_locations SET name = ?, address = ?, timezone = ?, \
             is_active = ?, slug = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&location.name)
        .bind(optional_text(&location.address))
        .bind(optional_text(&location.timezone))
        .bind(location.is_active)
        .bind(optional_text(&location.slug))
        .bind(location.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_locations WHERE business_id = ? AND id = ?",
            )
            .bind(business_id)
            .bind(location.id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if exists.is_none() {
                return Err(CoreError::LocationNotFound);
            }
        }
        Ok(())
    }

    async fn list_roles(&self, business_id: i64) -> Result<Vec<RoleRecord>, CoreError> {
        let query = format!(
            "SELECT {ROLE_COLUMNS} FROM hr_roles WHERE business_id = ? \
             ORDER BY is_system DESC, name ASC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut roles = Vec::with_capacity(rows.len());
        for row in &rows {
            roles.push(role_from_row(row)?);
        }
        Ok(roles)
    }

    async fn get_role(&self, business_id: i64, role_id: i64) -> Result<RoleRecord, CoreError> {
        let query = format!("SELECT {ROLE_COLUMNS} FROM hr_roles WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(role_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?
            .ok_or(CoreError::RoleNotFound)?;
        role_from_row(&row)
    }

    async fn create_role(
        &self,
        business_id: i64,
        role: &RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        let result = sqlx::query(
            "INSERT INTO hr_roles (owner_id, business_id, name, description, permissions, is_system) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&role.name)
        .bind(optional_text(&role.description))
        .bind(&role.permissions)
        .bind(role.is_system)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        let mut created = role.clone();
        created.id = result.last_insert_id() as i64;
        created.owner_id = business_id;
        created.business_id = business_id;
        created.created_at = None;
        created.updated_at = None;
        Ok(created)
    }

    async fn update_role(
        &self,
        business_id: i64,
        role: &RoleRecord,
    ) -> Result<RoleRecord, CoreError> {
        let result = sqlx::query(
            "UPDATE hr_roles SET name = ?, description = ?, permissions = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&role.name)
        .bind(optional_text(&role.description))
        .bind(&role.permissions)
        .bind(role.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        if result.rows_affected() == 0 {
            let exists = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_roles WHERE business_id = ? AND id = ?",
            )
            .bind(business_id)
            .bind(role.id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
            if exists.is_none() {
                return Err(CoreError::RoleNotFound);
            }
        }
        let mut updated = role.clone();
        updated.owner_id = business_id;
        updated.business_id = business_id;
        updated.created_at = None;
        updated.updated_at = None;
        Ok(updated)
    }

    async fn assign_role(
        &self,
        business_id: i64,
        employee_id: i64,
        role_id: i64,
    ) -> Result<(), CoreError> {
        sqlx::query(
            "INSERT INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE role_id = VALUES(role_id), updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(employee_id)
        .bind(role_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn get_hr_config(&self, business_id: i64) -> Result<HrConfigRecord, CoreError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), fiscal_year_start_month, default_currency, \
                    default_timezone, CAST(default_work_schedule_id AS SIGNED), \
                    CAST(overtime_enabled AS SIGNED), CAST(overtime_multiplier AS CHAR), \
                    CAST(directory_enabled AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at, work_week_start \
             FROM hr_company_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?
        .ok_or(CoreError::SetupNotComplete)?;
        Ok(HrConfigRecord {
            id: row.try_get::<i64, _>(0).map_err(other)?,
            owner_id: row.try_get::<i64, _>(1).map_err(other)?,
            business_id: row.try_get::<i64, _>(2).map_err(other)?,
            company_name: String::new(),
            fiscal_year_start_month: row.try_get::<i64, _>(3).map_err(other)? as i32,
            default_currency: row
                .try_get::<Option<String>, _>(4)
                .map_err(other)?
                .unwrap_or_default(),
            default_timezone: row
                .try_get::<Option<String>, _>(5)
                .map_err(other)?
                .unwrap_or_default(),
            default_work_schedule_id: row
                .try_get::<Option<i64>, _>(6)
                .map_err(other)?
                .unwrap_or(0),
            overtime_enabled: bool_from_row(&row, 7)?,
            overtime_multiplier: parse_decimal(row.try_get::<Option<String>, _>(8).map_err(other)?),
            directory_enabled: bool_from_row(&row, 9)?,
            work_week_start: row.try_get(12).map_err(other)?,
            created_at: row.try_get::<Option<NaiveDateTime>, _>(10).map_err(other)?,
            updated_at: row.try_get::<Option<NaiveDateTime>, _>(11).map_err(other)?,
        })
    }

    async fn upsert_hr_config(
        &self,
        business_id: i64,
        config: &HrConfigRecord,
    ) -> Result<HrConfigRecord, CoreError> {
        sqlx::query(
            "INSERT INTO hr_company_config \
             (owner_id, business_id, fiscal_year_start_month, default_currency, \
              default_timezone, default_work_schedule_id, overtime_enabled, overtime_multiplier, \
              directory_enabled, work_week_start) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, COALESCE(?, 'Monday')) \
             ON DUPLICATE KEY UPDATE \
              fiscal_year_start_month = VALUES(fiscal_year_start_month), \
              default_currency = VALUES(default_currency), \
              default_timezone = VALUES(default_timezone), \
              default_work_schedule_id = VALUES(default_work_schedule_id), \
              overtime_enabled = VALUES(overtime_enabled), \
              overtime_multiplier = VALUES(overtime_multiplier), \
              directory_enabled = VALUES(directory_enabled), \
              work_week_start = COALESCE(?, work_week_start), \
              updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(config.fiscal_year_start_month)
        .bind(&config.default_currency)
        .bind(&config.default_timezone)
        .bind(optional_id(config.default_work_schedule_id))
        .bind(config.overtime_enabled)
        .bind(format!("{:.2}", config.overtime_multiplier))
        .bind(config.directory_enabled)
        .bind(config.work_week_start.as_deref())
        .bind(config.work_week_start.as_deref())
        .execute(&self.pool)
        .await
        .map_err(other)?;
        self.get_hr_config(business_id).await
    }

    async fn get_business_name(&self, business_id: i64) -> Result<String, CoreError> {
        let row = sqlx::query(
            "SELECT COALESCE(NULLIF(c.site_name, ''), b.name) \
             FROM businesses b LEFT JOIN config c ON c.business_id = b.id \
             WHERE b.id = ? AND b.is_active = TRUE LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?
        .ok_or_else(|| CoreError::Other("business not found".to_string()))?;
        Ok(row
            .try_get::<Option<String>, _>(0)
            .map_err(other)?
            .unwrap_or_default())
    }

    async fn get_approval_chain(
        &self,
        business_id: i64,
        request_type: &str,
    ) -> Result<Option<ApprovalChainRecord>, CoreError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), request_type, name, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_approval_chains WHERE business_id = ? AND request_type = ?",
        )
        .bind(business_id)
        .bind(request_type)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let chain_id = row.try_get::<i64, _>(0).map_err(other)?;
        let levels_rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), CAST(approval_chain_id AS SIGNED), \
                    level_order, approver_type, CAST(approver_role_id AS SIGNED), \
                    CAST(approver_employee_id AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM hr_approval_chain_levels \
             WHERE business_id = ? AND approval_chain_id = ? \
             ORDER BY level_order ASC",
        )
        .bind(business_id)
        .bind(chain_id)
        .fetch_all(&self.pool)
        .await
        .map_err(other)?;
        let mut levels = Vec::with_capacity(levels_rows.len());
        for level in &levels_rows {
            levels.push(ApprovalChainLevelRecord {
                id: level.try_get::<i64, _>(0).map_err(other)?,
                owner_id: level.try_get::<i64, _>(1).map_err(other)?,
                business_id: level.try_get::<i64, _>(2).map_err(other)?,
                approval_chain_id: level.try_get::<i64, _>(3).map_err(other)?,
                level_order: level.try_get::<i64, _>(4).map_err(other)? as i32,
                approver_type: level
                    .try_get::<Option<String>, _>(5)
                    .map_err(other)?
                    .unwrap_or_default(),
                approver_role_id: level
                    .try_get::<Option<i64>, _>(6)
                    .map_err(other)?
                    .unwrap_or(0),
                approver_employee_id: level
                    .try_get::<Option<i64>, _>(7)
                    .map_err(other)?
                    .unwrap_or(0),
                created_at: level
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(other)?,
            });
        }
        Ok(Some(ApprovalChainRecord {
            id: chain_id,
            owner_id: row.try_get::<i64, _>(1).map_err(other)?,
            business_id: row.try_get::<i64, _>(2).map_err(other)?,
            request_type: row
                .try_get::<Option<String>, _>(3)
                .map_err(other)?
                .unwrap_or_default(),
            name: row
                .try_get::<Option<String>, _>(4)
                .map_err(other)?
                .unwrap_or_default(),
            levels,
            created_at: row.try_get::<Option<NaiveDateTime>, _>(5).map_err(other)?,
            updated_at: row.try_get::<Option<NaiveDateTime>, _>(6).map_err(other)?,
        }))
    }

    async fn upsert_approval_chain(
        &self,
        business_id: i64,
        chain: &ApprovalChainRecord,
    ) -> Result<ApprovalChainRecord, CoreError> {
        let mut tx = self.pool.begin().await.map_err(other)?;
        let result = sqlx::query(
            "INSERT INTO hr_approval_chains (owner_id, business_id, request_type, name) \
             VALUES (?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE name = VALUES(name), updated_at = NOW()",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&chain.request_type)
        .bind(&chain.name)
        .execute(&mut *tx)
        .await;
        let result = match result {
            Ok(value) => value,
            Err(error) => {
                let _ = tx.rollback().await;
                return Err(other(error));
            }
        };
        let mut chain_id = result.last_insert_id() as i64;
        if chain_id == 0 {
            let existing = sqlx::query(
                "SELECT CAST(id AS SIGNED) FROM hr_approval_chains \
                 WHERE business_id = ? AND request_type = ?",
            )
            .bind(business_id)
            .bind(&chain.request_type)
            .fetch_optional(&mut *tx)
            .await;
            let row = match existing {
                Ok(Some(row)) => row,
                Ok(None) => {
                    let _ = tx.rollback().await;
                    return Err(other("approval chain not found"));
                }
                Err(error) => {
                    let _ = tx.rollback().await;
                    return Err(other(error));
                }
            };
            chain_id = row.try_get::<i64, _>(0).map_err(other)?;
        }
        if let Err(error) = sqlx::query(
            "DELETE FROM hr_approval_chain_levels \
             WHERE business_id = ? AND approval_chain_id = ?",
        )
        .bind(business_id)
        .bind(chain_id)
        .execute(&mut *tx)
        .await
        {
            let _ = tx.rollback().await;
            return Err(other(error));
        }
        for level in &chain.levels {
            if let Err(error) = sqlx::query(
                "INSERT INTO hr_approval_chain_levels \
                 (owner_id, business_id, approval_chain_id, level_order, approver_type, \
                  approver_role_id, approver_employee_id) VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(chain_id)
            .bind(level.level_order)
            .bind(&level.approver_type)
            .bind(optional_id(level.approver_role_id))
            .bind(optional_id(level.approver_employee_id))
            .execute(&mut *tx)
            .await
            {
                let _ = tx.rollback().await;
                return Err(other(error));
            }
        }
        tx.commit().await.map_err(other)?;
        self.get_approval_chain(business_id, &chain.request_type)
            .await?
            .ok_or_else(|| other("approval chain not found"))
    }
}

async fn assign_default_employee_role_query(
    connection: &mut sqlx::MySqlConnection,
    business_id: i64,
    employee_id: i64,
) -> Result<(), CoreError> {
    sqlx::query(
        "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
         SELECT e.business_id, e.business_id, e.id, r.id \
         FROM hr_employees e JOIN hr_roles r ON r.business_id = e.business_id \
         WHERE e.business_id = ? AND e.id = ? AND r.name = 'Employee' \
           AND r.is_system = TRUE \
           AND NOT EXISTS (SELECT 1 FROM hr_employee_roles er \
                           WHERE er.business_id = e.business_id AND er.employee_id = e.id)",
    )
    .bind(business_id)
    .bind(employee_id)
    .execute(&mut *connection)
    .await
    .map_err(other)?;
    Ok(())
}

#[cfg(test)]
mod termination_tests;
