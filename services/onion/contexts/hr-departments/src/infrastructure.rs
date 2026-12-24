use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;
use std::collections::HashMap;

use crate::application::DepartmentRepository;
use crate::domain::{Department, DepartmentInput};

#[derive(Clone)]
pub struct SqlxDepartmentRepository {
    pool: MySqlPool,
}

impl SqlxDepartmentRepository {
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

#[async_trait]
impl DepartmentRepository for SqlxDepartmentRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Department>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, description, manager_staff_id, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM hr_departments WHERE business_id = ? ORDER BY name ASC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Department {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                description: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                manager_staff_id: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| e.to_string())?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(&self, input: &DepartmentInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO hr_departments (owner_id, business_id, name, description) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, business_id: i64, input: &DepartmentInput) -> Result<(), String> {
        sqlx::query(
            "UPDATE hr_departments SET name = ?, description = ?, updated_at = NOW() \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, department_id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM hr_departments WHERE id = ? AND business_id = ?")
            .bind(department_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn get_employee_id_by_user_id(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<i64, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED) FROM hr_employees \
             WHERE business_id = ? AND user_id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let row = row.ok_or_else(|| "employee not found".to_string())?;
        row.try_get::<i64, _>(0).map_err(|e| e.to_string())
    }

    async fn has_permission(
        &self,
        business_id: i64,
        employee_id: i64,
        permission_key: &str,
    ) -> Result<bool, String> {
        let rows = sqlx::query(
            "SELECT CAST(r.permissions AS CHAR) \
             FROM hr_roles r \
             JOIN hr_employee_roles er ON er.role_id = r.id AND er.business_id = r.business_id \
             WHERE er.business_id = ? AND er.employee_id = ?",
        )
        .bind(business_id)
        .bind(employee_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        for row in rows {
            let raw = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| e.to_string())?
                .unwrap_or_default();
            if let Ok(permissions) = serde_json::from_str::<HashMap<String, bool>>(&raw) {
                if permissions.get(permission_key).copied().unwrap_or(false) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
