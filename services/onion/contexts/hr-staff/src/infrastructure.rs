use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::database::begin_read_committed;
use onion_platform::email::same_address;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::StaffRepository;
use crate::domain::{SelfContact, Staff, StaffError, StaffInput, StaffUpdateInput};

#[derive(Clone)]
pub struct SqlxStaffRepository {
    pool: MySqlPool,
}

impl SqlxStaffRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn other(error: impl std::fmt::Display) -> StaffError {
    StaffError::Other(error.to_string())
}

async fn read_assignments(
    conn: &mut sqlx::MySqlConnection,
    business_id: i64,
    staff_id: i64,
) -> Result<(Vec<String>, Vec<String>), StaffError> {
    let courses = sqlx::query_scalar(
        "SELECT DISTINCT c.name FROM hr_staff s \
         JOIN hr_training_progress p ON p.staff_id = s.id \
         JOIN hr_training_courses c ON c.id = p.course_id AND c.business_id = s.business_id \
         WHERE s.business_id = ? AND s.id = ? ORDER BY c.name",
    )
    .bind(business_id)
    .bind(staff_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(other)?;
    let benefits = sqlx::query_scalar(
        "SELECT DISTINCT p.name FROM hr_staff s \
         JOIN hr_benefit_enrollments e ON e.employee_id = s.employee_id AND e.business_id = s.business_id \
         JOIN hr_benefit_plans p ON p.id = e.plan_id AND p.business_id = e.business_id \
         WHERE s.business_id = ? AND s.id = ? AND e.status = 'active' ORDER BY p.name",
    )
    .bind(business_id)
    .bind(staff_id)
    .fetch_all(conn)
    .await
    .map_err(other)?;
    Ok((courses, benefits))
}

fn decimal_string(value: f64) -> Option<String> {
    if value == 0.0 {
        None
    } else {
        Some(format!("{value}"))
    }
}

fn nullable_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn numeric_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn parse_date(raw: Option<String>) -> Option<NaiveDate> {
    let text = raw?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").ok()
}

fn parse_decimal(raw: Option<String>) -> f64 {
    raw.and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

const STAFF_SELECT: &str = "SELECT CAST(s.id AS SIGNED), CAST(s.owner_id AS SIGNED), \
    CAST(s.business_id AS SIGNED), CAST(s.user_id AS SIGNED), \
    CAST(s.department_id AS SIGNED), CAST(s.manager_staff_id AS SIGNED), \
    s.first_name, s.last_name, s.email, s.phone, s.role, s.employment_type, s.status, \
    CAST(s.salary AS CHAR), CAST(s.hourly_rate AS CHAR), CAST(s.overtime_rate AS CHAR), \
    CAST(s.start_date AS CHAR), CAST(s.end_date AS CHAR), s.address, \
    s.emergency_contact_name, s.emergency_contact_phone, CAST(s.apps AS CHAR), s.notes, \
    s.photo_url, s.bio, CAST(s.created_at AS DATETIME) AS created_at, CAST(s.updated_at AS DATETIME) AS updated_at \
    FROM hr_staff s \
    LEFT JOIN hr_departments d ON d.id = s.department_id AND d.business_id = s.business_id";

fn staff_from_row(row: &MySqlRow) -> Result<Staff, StaffError> {
    Ok(Staff {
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
        manager_staff_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(other)?
            .unwrap_or(0),
        first_name: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        last_name: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        email: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        phone: row
            .try_get::<Option<String>, _>(9)
            .map_err(other)?
            .unwrap_or_default(),
        role: row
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
        salary: parse_decimal(row.try_get::<Option<String>, _>(13).map_err(other)?),
        hourly_rate: parse_decimal(row.try_get::<Option<String>, _>(14).map_err(other)?),
        overtime_rate: parse_decimal(row.try_get::<Option<String>, _>(15).map_err(other)?),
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
        apps: row
            .try_get::<Option<String>, _>(21)
            .map_err(other)?
            .unwrap_or_default(),
        notes: row
            .try_get::<Option<String>, _>(22)
            .map_err(other)?
            .unwrap_or_default(),
        photo_url: row
            .try_get::<Option<String>, _>(23)
            .map_err(other)?
            .unwrap_or_default(),
        bio: row
            .try_get::<Option<String>, _>(24)
            .map_err(other)?
            .unwrap_or_default(),
        created_at: row.try_get::<Option<NaiveDateTime>, _>(25).map_err(other)?,
        updated_at: row.try_get::<Option<NaiveDateTime>, _>(26).map_err(other)?,
    })
}

fn boolean_prefix_query(search: &str) -> String {
    let terms: Vec<String> = search
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|term| !term.is_empty())
        .map(|term| format!("+{term}*"))
        .collect();
    terms.join(" ")
}

#[async_trait]
impl StaffRepository for SqlxStaffRepository {
    async fn list_staff(
        &self,
        business_id: i64,
        search: &str,
        department_id: &str,
        status: &str,
    ) -> Result<Vec<Staff>, StaffError> {
        let search = search.trim().to_string();
        let mut query = format!("{STAFF_SELECT} WHERE s.business_id = ?");
        if !search.is_empty() {
            query.push_str(
                " AND (s.email = ? OR s.phone = ? OR (? <> '' AND MATCH(s.first_name, s.last_name, s.email, s.role) AGAINST (? IN BOOLEAN MODE)))",
            );
        }
        if !department_id.is_empty() {
            query.push_str(" AND s.department_id = ?");
        }
        if !status.is_empty() {
            query.push_str(" AND s.status = ?");
        }
        query.push_str(" ORDER BY s.last_name ASC, s.first_name ASC");

        let mut statement = sqlx::query(sqlx::AssertSqlSafe(query.as_str())).bind(business_id);
        if !search.is_empty() {
            let term = boolean_prefix_query(&search);
            statement = statement
                .bind(&search)
                .bind(&search)
                .bind(term.clone())
                .bind(term);
        }
        if !department_id.is_empty() {
            statement = statement.bind(department_id);
        }
        if !status.is_empty() {
            statement = statement.bind(status);
        }
        let rows = statement.fetch_all(&self.pool).await.map_err(other)?;
        let mut staff = Vec::with_capacity(rows.len());
        for row in rows {
            staff.push(staff_from_row(&row)?);
        }
        Ok(staff)
    }

    async fn list_staff_directory(
        &self,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Staff>, StaffError> {
        let query = format!(
            "{STAFF_SELECT} WHERE s.business_id = ? ORDER BY s.last_name ASC, s.first_name ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(other)?;
        let mut staff = Vec::with_capacity(rows.len());
        for row in rows {
            staff.push(staff_from_row(&row)?);
        }
        Ok(staff)
    }

    async fn count_staff_directory(&self, business_id: i64) -> Result<i64, StaffError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM hr_staff WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(other)?;
        Ok(total)
    }

    async fn create_staff(&self, input: &StaffInput) -> Result<i64, StaffError> {
        let employment_type = if input.employment_type.is_empty() {
            "full_time"
        } else {
            input.employment_type.as_str()
        };
        let status = if input.status.is_empty() {
            "active"
        } else {
            input.status.as_str()
        };
        let apps = if input.apps.is_empty() {
            "[]".to_string()
        } else {
            input.apps.clone()
        };
        let mut transaction = begin_read_committed(&self.pool).await.map_err(other)?;
        let result = sqlx::query(
            "INSERT INTO hr_staff \
             (owner_id, business_id, user_id, department_id, manager_staff_id, first_name, last_name, email, phone, role, \
              employment_type, status, salary, hourly_rate, overtime_rate, start_date, end_date, \
              address, emergency_contact_name, emergency_contact_phone, apps, notes, photo_url, bio) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(numeric_id(input.user_id))
        .bind(numeric_id(input.department_id))
        .bind(numeric_id(input.manager_staff_id))
        .bind(&input.first_name)
        .bind(&input.last_name)
        .bind(&input.email)
        .bind(nullable_text(&input.phone))
        .bind(&input.role)
        .bind(employment_type)
        .bind(status)
        .bind(decimal_string(input.salary))
        .bind(decimal_string(input.hourly_rate))
        .bind(decimal_string(input.overtime_rate))
        .bind(parse_date(Some(input.start_date.clone())))
        .bind(parse_date(Some(input.end_date.clone())))
        .bind(nullable_text(&input.address))
        .bind(nullable_text(&input.emergency_contact_name))
        .bind(nullable_text(&input.emergency_contact_phone))
        .bind(apps)
        .bind(nullable_text(&input.notes))
        .bind(nullable_text(&input.photo_url))
        .bind(nullable_text(&input.bio))
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        let staff_id = result.last_insert_id() as i64;
        sync_employee_from_staff(&mut transaction, input.business_id, staff_id).await?;
        transaction.commit().await.map_err(other)?;
        Ok(staff_id)
    }

    async fn update_staff(
        &self,
        business_id: i64,
        input: &StaffUpdateInput,
    ) -> Result<(), StaffError> {
        let apps = if input.apps.is_empty() {
            "[]".to_string()
        } else {
            input.apps.clone()
        };
        let mut transaction = self.pool.begin().await.map_err(other)?;
        sqlx::query(
            "UPDATE hr_staff \
             SET department_id = ?, manager_staff_id = ?, first_name = ?, last_name = ?, email = ?, phone = ?, \
                 role = ?, employment_type = ?, status = ?, salary = ?, hourly_rate = ?, \
                 overtime_rate = ?, end_date = ?, address = ?, emergency_contact_name = ?, \
                 emergency_contact_phone = ?, apps = ?, notes = ?, photo_url = ?, bio = ?, \
                 updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(numeric_id(input.department_id))
        .bind(numeric_id(input.manager_staff_id))
        .bind(&input.first_name)
        .bind(&input.last_name)
        .bind(&input.email)
        .bind(nullable_text(&input.phone))
        .bind(&input.role)
        .bind(nullable_text(&input.employment_type))
        .bind(nullable_text(&input.status))
        .bind(decimal_string(input.salary))
        .bind(decimal_string(input.hourly_rate))
        .bind(decimal_string(input.overtime_rate))
        .bind(parse_date(Some(input.end_date.clone())))
        .bind(nullable_text(&input.address))
        .bind(nullable_text(&input.emergency_contact_name))
        .bind(nullable_text(&input.emergency_contact_phone))
        .bind(apps)
        .bind(nullable_text(&input.notes))
        .bind(nullable_text(&input.photo_url))
        .bind(nullable_text(&input.bio))
        .bind(input.id)
        .bind(business_id)
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        sync_employee_from_staff(&mut transaction, business_id, input.id).await?;
        transaction.commit().await.map_err(other)?;
        Ok(())
    }

    async fn get_staff_by_id(&self, business_id: i64, staff_id: i64) -> Result<Staff, StaffError> {
        let query = format!("SELECT * FROM ({STAFF_SELECT} WHERE s.id = ? AND s.business_id = ? LIMIT 1) AS staff_row");
        let _ = query;
        let query = "SELECT CAST(s.id AS SIGNED), CAST(s.owner_id AS SIGNED), \
            CAST(s.business_id AS SIGNED), CAST(s.user_id AS SIGNED), \
            CAST(s.department_id AS SIGNED), CAST(s.manager_staff_id AS SIGNED), \
            s.first_name, s.last_name, s.email, s.phone, s.role, s.employment_type, s.status, \
            CAST(s.salary AS CHAR), CAST(s.hourly_rate AS CHAR), CAST(s.overtime_rate AS CHAR), \
            CAST(s.start_date AS CHAR), CAST(s.end_date AS CHAR), s.address, \
            s.emergency_contact_name, s.emergency_contact_phone, CAST(s.apps AS CHAR), s.notes, \
            s.photo_url, s.bio, CAST(s.created_at AS DATETIME) AS created_at, CAST(s.updated_at AS DATETIME) AS updated_at \
            FROM hr_staff s WHERE s.id = ? AND s.business_id = ? LIMIT 1";
        let row = sqlx::query(query)
            .bind(staff_id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(other)?;
        match row {
            Some(row) => staff_from_row(&row),
            None => Err(StaffError::NotFound),
        }
    }

    async fn staff_assignments(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<(Vec<String>, Vec<String>), StaffError> {
        let mut conn = self.pool.acquire().await.map_err(other)?;
        read_assignments(&mut conn, business_id, staff_id).await
    }

    async fn delete_staff(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        let mut transaction = self.pool.begin().await.map_err(other)?;
        sqlx::query(
            "UPDATE hr_staff SET status = 'terminated', updated_at = NOW() WHERE id = ? AND business_id = ?",
        )
        .bind(staff_id)
        .bind(business_id)
        .execute(&mut *transaction)
        .await
        .map_err(other)?;
        sync_employee_from_staff(&mut transaction, business_id, staff_id).await?;
        transaction.commit().await.map_err(other)?;
        Ok(())
    }

    async fn clock_in(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        sqlx::query(
            "UPDATE hr_shifts SET clock_in_at = NOW(), status = 'in_progress', updated_at = NOW() \
             WHERE business_id = ? AND staff_id = ? AND date = CURDATE() AND clock_in_at IS NULL \
             ORDER BY start_time ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(staff_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn clock_out(&self, business_id: i64, staff_id: i64) -> Result<(), StaffError> {
        sqlx::query(
            "UPDATE hr_shifts SET clock_out_at = NOW(), status = 'completed', \
                 hours_worked = GREATEST(0, (TIMESTAMPDIFF(MINUTE, clock_in_at, NOW()) - COALESCE(break_duration_minutes, 0)) / 60.0), \
                 updated_at = NOW() \
             WHERE business_id = ? AND staff_id = ? AND clock_in_at IS NOT NULL AND clock_out_at IS NULL \
             ORDER BY clock_in_at DESC LIMIT 1",
        )
        .bind(business_id)
        .bind(staff_id)
        .execute(&self.pool)
        .await
        .map_err(other)?;
        Ok(())
    }

    async fn get_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<SelfContact, StaffError> {
        if business_id <= 0 || user_id <= 0 {
            return Ok(SelfContact::default());
        }
        let row = sqlx::query(
            "SELECT phone, address, emergency_contact_name, emergency_contact_phone \
             FROM hr_staff WHERE business_id = ? AND user_id = ? \
             ORDER BY (status = 'terminated') ASC, id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        if let Some(row) = row {
            return Ok(SelfContact {
                has_record: true,
                phone: row
                    .try_get::<Option<String>, _>(0)
                    .map_err(other)?
                    .unwrap_or_default(),
                address: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(other)?
                    .unwrap_or_default(),
                emergency_contact_name: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(other)?
                    .unwrap_or_default(),
                emergency_contact_phone: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(other)?
                    .unwrap_or_default(),
            });
        }
        let row = sqlx::query(
            "SELECT phone, address, emergency_contact_name, emergency_contact_phone \
             FROM hr_employees WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(other)?;
        match row {
            Some(row) => Ok(SelfContact {
                has_record: true,
                phone: row
                    .try_get::<Option<String>, _>(0)
                    .map_err(other)?
                    .unwrap_or_default(),
                address: row
                    .try_get::<Option<String>, _>(1)
                    .map_err(other)?
                    .unwrap_or_default(),
                emergency_contact_name: row
                    .try_get::<Option<String>, _>(2)
                    .map_err(other)?
                    .unwrap_or_default(),
                emergency_contact_phone: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(other)?
                    .unwrap_or_default(),
            }),
            None => Ok(SelfContact::default()),
        }
    }

    async fn update_my_contact(
        &self,
        business_id: i64,
        user_id: i64,
        input: &SelfContact,
    ) -> Result<SelfContact, StaffError> {
        if business_id <= 0 || user_id <= 0 {
            return Err(StaffError::NotFound);
        }
        let mut transaction = self.pool.begin().await.map_err(other)?;
        let staff_row = sqlx::query(
            "SELECT employee_id FROM hr_staff WHERE business_id = ? AND user_id = ? \
             ORDER BY (status = 'terminated') ASC, id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(other)?;
        let has_staff = staff_row.is_some();
        let staff_employee_id: i64 = staff_row
            .as_ref()
            .and_then(|row| row.try_get::<Option<i64>, _>(0).ok().flatten())
            .unwrap_or(0);
        let employee_exists: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM hr_employees WHERE business_id = ? AND user_id = ?",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(other)?;
        let has_employee = employee_exists > 0;
        if !has_staff && !has_employee {
            return Err(StaffError::NotFound);
        }
        let phone = nullable_text(&input.phone);
        let address = nullable_text(&input.address);
        let emergency_name = nullable_text(&input.emergency_contact_name);
        let emergency_phone = nullable_text(&input.emergency_contact_phone);
        if has_staff {
            sqlx::query(
                "UPDATE hr_staff SET phone = ?, address = ?, emergency_contact_name = ?, \
                     emergency_contact_phone = ?, updated_at = NOW() \
                 WHERE business_id = ? AND user_id = ?",
            )
            .bind(phone)
            .bind(address)
            .bind(emergency_name)
            .bind(emergency_phone)
            .bind(business_id)
            .bind(user_id)
            .execute(&mut *transaction)
            .await
            .map_err(other)?;
        }
        if has_employee {
            sqlx::query(
                "UPDATE hr_employees SET phone = ?, address = ?, emergency_contact_name = ?, \
                     emergency_contact_phone = ?, updated_at = NOW() \
                 WHERE business_id = ? AND user_id = ?",
            )
            .bind(phone)
            .bind(address)
            .bind(emergency_name)
            .bind(emergency_phone)
            .bind(business_id)
            .bind(user_id)
            .execute(&mut *transaction)
            .await
            .map_err(other)?;
        }
        if has_staff && staff_employee_id > 0 {
            sqlx::query(
                "UPDATE hr_employees SET phone = ?, address = ?, emergency_contact_name = ?, \
                     emergency_contact_phone = ?, updated_at = NOW() \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(phone)
            .bind(address)
            .bind(emergency_name)
            .bind(emergency_phone)
            .bind(business_id)
            .bind(staff_employee_id)
            .execute(&mut *transaction)
            .await
            .map_err(other)?;
        }
        transaction.commit().await.map_err(other)?;
        Ok(SelfContact {
            has_record: true,
            phone: input.phone.clone(),
            address: input.address.clone(),
            emergency_contact_name: input.emergency_contact_name.clone(),
            emergency_contact_phone: input.emergency_contact_phone.clone(),
        })
    }
}

struct SyncStaffRow {
    owner_id: i64,
    business_id: i64,
    staff_id: i64,
    employee_id: Option<i64>,
    user_id: Option<i64>,
    department_id: Option<i64>,
    first_name: String,
    last_name: String,
    email: String,
    phone: Option<String>,
    employment_type: Option<String>,
    status: Option<String>,
    salary: Option<String>,
    hourly_rate: Option<String>,
    overtime_rate: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    address: Option<String>,
    emergency_contact_name: Option<String>,
    emergency_contact_phone: Option<String>,
    notes: Option<String>,
}

async fn sync_employee_from_staff(
    transaction: &mut sqlx::Transaction<'_, sqlx::MySql>,
    business_id: i64,
    staff_id: i64,
) -> Result<(), StaffError> {
    let row = sqlx::query(
        "SELECT CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), CAST(id AS SIGNED), \
                CAST(employee_id AS SIGNED), CAST(user_id AS SIGNED), CAST(department_id AS SIGNED), \
                first_name, last_name, email, phone, employment_type, status, \
                CAST(salary AS CHAR), CAST(hourly_rate AS CHAR), CAST(overtime_rate AS CHAR), \
                CAST(start_date AS CHAR), CAST(end_date AS CHAR), address, \
                emergency_contact_name, emergency_contact_phone, notes \
         FROM hr_staff WHERE business_id = ? AND id = ?",
    )
    .bind(business_id)
    .bind(staff_id)
    .fetch_optional(&mut **transaction)
    .await
    .map_err(other)?;
    let Some(row) = row else {
        return Ok(());
    };
    let staff = SyncStaffRow {
        owner_id: row
            .try_get::<Option<i64>, _>(0)
            .map_err(other)?
            .unwrap_or(0),
        business_id: row
            .try_get::<Option<i64>, _>(1)
            .map_err(other)?
            .unwrap_or(0),
        staff_id: row
            .try_get::<Option<i64>, _>(2)
            .map_err(other)?
            .unwrap_or(0),
        employee_id: row.try_get::<Option<i64>, _>(3).map_err(other)?,
        user_id: row.try_get::<Option<i64>, _>(4).map_err(other)?,
        department_id: row.try_get::<Option<i64>, _>(5).map_err(other)?,
        first_name: row
            .try_get::<Option<String>, _>(6)
            .map_err(other)?
            .unwrap_or_default(),
        last_name: row
            .try_get::<Option<String>, _>(7)
            .map_err(other)?
            .unwrap_or_default(),
        email: row
            .try_get::<Option<String>, _>(8)
            .map_err(other)?
            .unwrap_or_default(),
        phone: row.try_get::<Option<String>, _>(9).map_err(other)?,
        employment_type: row.try_get::<Option<String>, _>(10).map_err(other)?,
        status: row.try_get::<Option<String>, _>(11).map_err(other)?,
        salary: row.try_get::<Option<String>, _>(12).map_err(other)?,
        hourly_rate: row.try_get::<Option<String>, _>(13).map_err(other)?,
        overtime_rate: row.try_get::<Option<String>, _>(14).map_err(other)?,
        start_date: parse_date(row.try_get::<Option<String>, _>(15).map_err(other)?),
        end_date: parse_date(row.try_get::<Option<String>, _>(16).map_err(other)?),
        address: row.try_get::<Option<String>, _>(17).map_err(other)?,
        emergency_contact_name: row.try_get::<Option<String>, _>(18).map_err(other)?,
        emergency_contact_phone: row.try_get::<Option<String>, _>(19).map_err(other)?,
        notes: row.try_get::<Option<String>, _>(20).map_err(other)?,
    };

    let mut employee_id = staff.employee_id.filter(|value| *value > 0);
    if employee_id.is_none() {
        if let Some(user_id) = staff.user_id.filter(|value| *value > 0) {
            let found = sqlx::query_scalar::<_, i64>(
                "SELECT id FROM hr_employees WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
            )
            .bind(staff.business_id)
            .bind(user_id)
            .fetch_optional(&mut **transaction)
            .await
            .map_err(other)?;
            employee_id = found;
        }
    }
    if employee_id.is_none() && !staff.email.is_empty() {
        let email = staff.email.trim().to_lowercase();
        let found = sqlx::query_as::<_, (i64, String)>(
            "SELECT id, email FROM hr_employees WHERE business_id = ? AND email = ? ORDER BY id ASC",
        )
        .bind(staff.business_id)
        .bind(&email)
        .fetch_all(&mut **transaction)
        .await
        .map_err(other)?;
        employee_id = found
            .into_iter()
            .find(|(_, stored)| same_address(stored, &email))
            .map(|(id, _)| id);
    }
    let employment_type = staff
        .employment_type
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "full_time".to_string());
    let status = staff
        .status
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "active".to_string());

    if let Some(employee_id) = employee_id {
        sqlx::query(
            "UPDATE hr_employees \
             SET user_id = COALESCE(?, user_id), department_id = ?, first_name = ?, last_name = ?, \
                 email = ?, phone = ?, employment_type = ?, status = ?, salary = ?, hourly_rate = ?, \
                 overtime_rate = ?, start_date = ?, end_date = ?, address = ?, \
                 emergency_contact_name = ?, emergency_contact_phone = ?, notes = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(staff.user_id)
        .bind(staff.department_id)
        .bind(&staff.first_name)
        .bind(&staff.last_name)
        .bind(&staff.email)
        .bind(&staff.phone)
        .bind(&employment_type)
        .bind(&status)
        .bind(&staff.salary)
        .bind(&staff.hourly_rate)
        .bind(&staff.overtime_rate)
        .bind(staff.start_date)
        .bind(staff.end_date)
        .bind(&staff.address)
        .bind(&staff.emergency_contact_name)
        .bind(&staff.emergency_contact_phone)
        .bind(&staff.notes)
        .bind(employee_id)
        .bind(staff.business_id)
        .execute(&mut **transaction)
        .await
        .map_err(other)?;
        sqlx::query("UPDATE hr_staff SET employee_id = ? WHERE id = ? AND business_id = ?")
            .bind(employee_id)
            .bind(staff.staff_id)
            .bind(staff.business_id)
            .execute(&mut **transaction)
            .await
            .map_err(other)?;
        return Ok(());
    }

    let result = sqlx::query(
        "INSERT INTO hr_employees \
         (owner_id, business_id, user_id, department_id, first_name, last_name, email, phone, \
          employment_type, status, salary, hourly_rate, overtime_rate, start_date, \
          end_date, address, emergency_contact_name, emergency_contact_phone, notes) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(staff.owner_id)
    .bind(staff.business_id)
    .bind(staff.user_id)
    .bind(staff.department_id)
    .bind(&staff.first_name)
    .bind(&staff.last_name)
    .bind(&staff.email)
    .bind(&staff.phone)
    .bind(&employment_type)
    .bind(&status)
    .bind(&staff.salary)
    .bind(&staff.hourly_rate)
    .bind(&staff.overtime_rate)
    .bind(staff.start_date)
    .bind(staff.end_date)
    .bind(&staff.address)
    .bind(&staff.emergency_contact_name)
    .bind(&staff.emergency_contact_phone)
    .bind(&staff.notes)
    .execute(&mut **transaction)
    .await
    .map_err(other)?;
    let new_employee_id = result.last_insert_id() as i64;
    sqlx::query(
        "INSERT IGNORE INTO hr_employee_roles (owner_id, business_id, employee_id, role_id) \
         SELECT e.business_id, e.business_id, e.id, r.id \
         FROM hr_employees e \
         JOIN hr_roles r ON r.business_id = e.business_id \
         WHERE e.business_id = ? AND e.id = ? AND r.name = 'Employee' AND r.is_system = TRUE \
           AND NOT EXISTS (SELECT 1 FROM hr_employee_roles er \
                           WHERE er.business_id = e.business_id AND er.employee_id = e.id)",
    )
    .bind(staff.business_id)
    .bind(new_employee_id)
    .execute(&mut **transaction)
    .await
    .map_err(other)?;
    sqlx::query("UPDATE hr_staff SET employee_id = ? WHERE id = ? AND business_id = ?")
        .bind(new_employee_id)
        .bind(staff.staff_id)
        .bind(staff.business_id)
        .execute(&mut **transaction)
        .await
        .map_err(other)?;
    Ok(())
}

#[cfg(test)]
mod address_tests;

#[cfg(test)]
mod assignment_tests;
