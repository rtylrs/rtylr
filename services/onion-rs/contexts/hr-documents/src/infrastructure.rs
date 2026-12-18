use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::DocumentRepository;
use crate::domain::{Document, DocumentError, DocumentInput};

#[derive(Clone)]
pub struct SqlxDocumentRepository {
    pool: MySqlPool,
}

impl SqlxDocumentRepository {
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

fn parse_expiry_date(value: &str) -> Option<NaiveDateTime> {
    if value.is_empty() {
        return None;
    }
    if let Ok(day) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return day.and_hms_opt(0, 0, 0);
    }
    if let Ok(timestamp) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(timestamp.with_timezone(&Utc).naive_utc());
    }
    if let Ok(parsed) = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S") {
        return Some(parsed);
    }
    None
}

fn format_date_time(raw: Option<String>) -> String {
    let Some(raw) = raw else {
        return String::new();
    };
    if let Ok(day) = NaiveDate::parse_from_str(&raw, "%Y-%m-%d") {
        return format!("{}T00:00:00Z", day.format("%Y-%m-%d"));
    }
    raw
}

fn document_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Document, DocumentError> {
    Ok(Document {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| DocumentError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| DocumentError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| DocumentError::Other(e.to_string()))?,
        staff_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(|e| DocumentError::Other(e.to_string()))?
            .unwrap_or(0),
        name: row
            .try_get::<String, _>(4)
            .map_err(|e| DocumentError::Other(e.to_string()))?,
        document_type: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| DocumentError::Other(e.to_string()))?
            .unwrap_or_default(),
        file_url: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| DocumentError::Other(e.to_string()))?
            .unwrap_or_default(),
        expiry_date: format_date_time(
            row.try_get::<Option<String>, _>(7)
                .map_err(|e| DocumentError::Other(e.to_string()))?,
        ),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| DocumentError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl DocumentRepository for SqlxDocumentRepository {
    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    staff_id, name, type, file_url, CAST(expiry_date AS CHAR), created_at \
             FROM hr_documents WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| DocumentError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(document_from_row(row)?);
        }
        Ok(items)
    }

    async fn create(&self, business_id: i64, input: &DocumentInput) -> Result<i64, DocumentError> {
        let expiry_date = parse_expiry_date(&input.expiry_date);
        let result = if input.staff_id == 0 {
            sqlx::query(
                "INSERT INTO hr_documents \
                   (owner_id, business_id, name, type, file_url, expiry_date) \
                 VALUES (?, ?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(&input.name)
            .bind(optional(&input.document_type))
            .bind(optional(&input.file_url))
            .bind(expiry_date)
            .execute(&self.pool)
            .await
            .map_err(|error| DocumentError::Other(error.to_string()))?
        } else {
            sqlx::query(
                "INSERT INTO hr_documents \
                   (owner_id, business_id, staff_id, name, type, file_url, expiry_date) \
                 SELECT ?, ?, staff.id, ?, ?, ?, ? \
                 FROM hr_staff AS staff \
                 WHERE staff.id = ? AND staff.business_id = ? \
                 LIMIT 1",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(&input.name)
            .bind(optional(&input.document_type))
            .bind(optional(&input.file_url))
            .bind(expiry_date)
            .bind(input.staff_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| DocumentError::Other(error.to_string()))?
        };
        if result.rows_affected() == 0 {
            if input.staff_id != 0 {
                return Err(DocumentError::StaffNotFound);
            }
            return Err(DocumentError::Other(
                "sql: no rows in result set".to_string(),
            ));
        }
        Ok(result.last_insert_id() as i64)
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), DocumentError> {
        let result = sqlx::query("DELETE FROM hr_documents WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| DocumentError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(DocumentError::NotFound);
        }
        Ok(())
    }
}
