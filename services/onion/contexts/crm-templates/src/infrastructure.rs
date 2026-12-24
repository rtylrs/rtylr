use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::TemplateRepository;
use crate::domain::{Template, TemplateError, TemplateInput, TemplateUpdateInput};

#[derive(Clone)]
pub struct SqlxTemplateRepository {
    pool: MySqlPool,
}

impl SqlxTemplateRepository {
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

fn template_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Template, TemplateError> {
    let variables = row
        .try_get::<Option<String>, _>(7)
        .map_err(|e| TemplateError::Other(e.to_string()))?
        .map(|value| value.into_bytes())
        .unwrap_or_else(|| b"[]".to_vec());
    Ok(Template {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        name: row
            .try_get::<String, _>(3)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        template_type: row
            .try_get::<String, _>(4)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        subject: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| TemplateError::Other(e.to_string()))?
            .unwrap_or_default(),
        body: row
            .try_get::<String, _>(6)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        variables,
        is_active: row
            .try_get::<Option<i64>, _>(8)
            .map_err(|e| TemplateError::Other(e.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(|e| TemplateError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl TemplateRepository for SqlxTemplateRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Template>, TemplateError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, type, subject, body, CAST(variables AS CHAR), CAST(is_active AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM crm_templates t WHERE business_id = ? \
             ORDER BY t.created_at DESC, id DESC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| TemplateError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(template_from_row(row)?);
        }
        Ok(items)
    }

    async fn create(&self, input: &TemplateInput) -> Result<i64, TemplateError> {
        let variables = std::str::from_utf8(&input.variables)
            .map_err(|error| TemplateError::Other(error.to_string()))?;
        let result = sqlx::query(
            "INSERT INTO crm_templates \
               (owner_id, business_id, name, type, subject, body, variables, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.owner_id)
        .bind(input.business_id)
        .bind(&input.name)
        .bind(&input.template_type)
        .bind(optional(&input.subject))
        .bind(&input.body)
        .bind(variables)
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| TemplateError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, input: &TemplateUpdateInput) -> Result<(), TemplateError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let variables = std::str::from_utf8(&input.variables)
            .map_err(|error| TemplateError::Other(error.to_string()))?;
        let result = sqlx::query(
            "UPDATE crm_templates \
             SET name = ?, type = ?, subject = ?, body = ?, variables = ?, is_active = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(&input.template_type)
        .bind(optional(&input.subject))
        .bind(&input.body)
        .bind(variables)
        .bind(input.is_active)
        .bind(input.id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| TemplateError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(TemplateError::NotFound);
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, template_id: i64) -> Result<(), TemplateError> {
        let result = sqlx::query("DELETE FROM crm_templates WHERE id = ? AND business_id = ?")
            .bind(template_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| TemplateError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(TemplateError::NotFound);
        }
        Ok(())
    }
}
