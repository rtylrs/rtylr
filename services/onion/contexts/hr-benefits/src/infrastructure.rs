use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::BenefitRepository;
use crate::domain::{BenefitEnrollment, BenefitError, BenefitPlan, BenefitPlanInput};

#[derive(Clone)]
pub struct SqlxBenefitRepository {
    pool: MySqlPool,
}

impl SqlxBenefitRepository {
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

fn parse_cents(raw: Option<String>) -> i64 {
    raw.and_then(|value| onion_platform::money::from_string(&value))
        .unwrap_or(0)
}

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

fn enrollment_from_row(row: &sqlx::mysql::MySqlRow) -> Result<BenefitEnrollment, BenefitError> {
    Ok(BenefitEnrollment {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        employee_id: row
            .try_get::<i64, _>(3)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        plan_id: row
            .try_get::<i64, _>(4)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| BenefitError::Other(e.to_string()))?
            .unwrap_or_default(),
        enrolled_at: row
            .try_get::<Option<NaiveDateTime>, _>(6)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
        cancelled_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| BenefitError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl BenefitRepository for SqlxBenefitRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<BenefitPlan>, BenefitError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), name, type, provider, \
                    CAST(cost_employer AS CHAR), CAST(cost_employee AS CHAR), \
                    CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM hr_benefit_plans WHERE business_id = ? ORDER BY name ASC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(BenefitPlan {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| BenefitError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| BenefitError::Other(e.to_string()))?,
                business_id,
                name: row
                    .try_get::<String, _>(2)
                    .map_err(|e| BenefitError::Other(e.to_string()))?,
                plan_type: row
                    .try_get::<Option<String>, _>(3)
                    .map_err(|e| BenefitError::Other(e.to_string()))?
                    .unwrap_or_default(),
                provider: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| BenefitError::Other(e.to_string()))?
                    .unwrap_or_default(),
                cost_employer_cents: parse_cents(
                    row.try_get::<Option<String>, _>(5)
                        .map_err(|e| BenefitError::Other(e.to_string()))?,
                ),
                cost_employee_cents: parse_cents(
                    row.try_get::<Option<String>, _>(6)
                        .map_err(|e| BenefitError::Other(e.to_string()))?,
                ),
                is_active: row
                    .try_get::<Option<i64>, _>(7)
                    .map_err(|e| BenefitError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| BenefitError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        business_id: i64,
        input: &BenefitPlanInput,
    ) -> Result<i64, BenefitError> {
        let plan_type = if input.plan_type.is_empty() {
            "other"
        } else {
            input.plan_type.as_str()
        };
        let result = sqlx::query(
            "INSERT INTO hr_benefit_plans \
               (owner_id, business_id, name, type, provider, cost_employer, cost_employee, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(plan_type)
        .bind(optional(&input.provider))
        .bind(format_price(input.cost_employer))
        .bind(format_price(input.cost_employee))
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn create_enrollment(
        &self,
        business_id: i64,
        employee_id: i64,
        plan_id: i64,
    ) -> Result<BenefitEnrollment, BenefitError> {
        let plan = sqlx::query("SELECT id FROM hr_benefit_plans WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(plan_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| BenefitError::Other(error.to_string()))?;
        if plan.is_none() {
            return Err(BenefitError::PlanNotFound);
        }
        let result = sqlx::query(
            "INSERT INTO hr_benefit_enrollments \
               (owner_id, business_id, employee_id, plan_id, status) \
             VALUES (?, ?, ?, ?, 'active')",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(employee_id)
        .bind(plan_id)
        .execute(&self.pool)
        .await
        .map_err(|error| {
            if error
                .as_database_error()
                .map(|db| db.is_unique_violation())
                .unwrap_or(false)
            {
                BenefitError::AlreadyEnrolled
            } else {
                BenefitError::Other(error.to_string())
            }
        })?;
        let id = result.last_insert_id() as i64;
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(employee_id AS SIGNED), CAST(plan_id AS SIGNED), status, \
                    CAST(enrolled_at AS DATETIME) AS enrolled_at, CAST(cancelled_at AS DATETIME) AS cancelled_at \
             FROM hr_benefit_enrollments WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        enrollment_from_row(&row)
    }

    async fn list_enrollments_by_employee(
        &self,
        business_id: i64,
        employee_id: i64,
        limit: i32,
        offset: i64,
    ) -> Result<(Vec<BenefitEnrollment>, i64), BenefitError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(employee_id AS SIGNED), CAST(plan_id AS SIGNED), status, \
                    CAST(enrolled_at AS DATETIME) AS enrolled_at, CAST(cancelled_at AS DATETIME) AS cancelled_at \
             FROM hr_benefit_enrollments \
             WHERE business_id = ? AND employee_id = ? \
             ORDER BY hr_benefit_enrollments.enrolled_at DESC, hr_benefit_enrollments.id DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        let total_row = sqlx::query(
            "SELECT COUNT(*) FROM hr_benefit_enrollments \
             WHERE business_id = ? AND employee_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        let total = total_row
            .try_get::<i64, _>(0)
            .map_err(|e| BenefitError::Other(e.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(enrollment_from_row(row)?);
        }
        Ok((items, total))
    }

    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, BenefitError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| BenefitError::Other(error.to_string()))?;
        let row = row.ok_or_else(|| BenefitError::Other("employee not found".to_string()))?;
        row.try_get::<i64, _>(0)
            .map_err(|error| BenefitError::Other(error.to_string()))
    }
}
