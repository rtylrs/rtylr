use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime, Utc};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::DocumentRepository;
use crate::domain::{
    Document, DocumentError, DocumentInput, DocumentReader, LegacyCreateDocumentParams,
    LegacyDocumentError, LegacyDocumentRecord,
};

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

/// The total when this page is the last one, so the count query can be skipped.
fn total_from_page(rows: usize, limit: i32, offset: i32) -> Option<i64> {
    let rows = rows as i64;
    let is_last = rows < i64::from(limit) && (rows > 0 || offset == 0);
    is_last.then(|| i64::from(offset) + rows)
}

#[async_trait]
impl DocumentRepository for SqlxDocumentRepository {
    async fn list_paginated(
        &self,
        business_id: i64,
        reader: DocumentReader,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Document>, DocumentError> {
        let own_user_id = reader.own_user_id();
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    staff_id, name, type, file_url, CAST(expiry_date AS CHAR), \
                    CAST(created_at AS DATETIME) \
             FROM hr_documents WHERE business_id = ? \
               AND (? IS NULL OR COALESCE(staff_id, 0) = 0 OR staff_id IN \
                 (SELECT staff.id FROM hr_staff AS staff \
                  LEFT JOIN hr_employees AS employee \
                    ON employee.id = staff.employee_id AND employee.business_id = staff.business_id \
                  WHERE staff.business_id = ? \
                    AND COALESCE(NULLIF(staff.user_id, 0), employee.user_id) = ?)) \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(own_user_id)
        .bind(business_id)
        .bind(own_user_id)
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

    async fn list_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        employee_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError> {
        let own_user_id = reader.own_user_id();
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {LEGACY_DOCUMENT_COLUMNS} FROM hr_employee_documents \
             WHERE business_id = ? AND (? = 0 OR employee_id = ?) AND {OWN_EMPLOYEE_DOCUMENT} \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        )))
        .bind(business_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(own_user_id)
        .bind(own_user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(legacy_other)?;
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(legacy_document_from_row(&row)?);
        }
        self.populate_legacy_employee_names(business_id, &mut records)
            .await?;
        if let Some(total) = total_from_page(records.len(), limit, offset) {
            return Ok((records, total));
        }
        let total_row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM hr_employee_documents \
             WHERE business_id = ? AND (? = 0 OR employee_id = ?) AND {OWN_EMPLOYEE_DOCUMENT}"
        )))
        .bind(business_id)
        .bind(employee_id)
        .bind(employee_id)
        .bind(own_user_id)
        .bind(own_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(legacy_other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(legacy_other)?;
        Ok((records, total))
    }

    async fn list_expiring_legacy_documents(
        &self,
        business_id: i64,
        reader: DocumentReader,
        days: i32,
        limit: i32,
        offset: i32,
    ) -> Result<(Vec<LegacyDocumentRecord>, i64), LegacyDocumentError> {
        let own_user_id = reader.own_user_id();
        let cutoff = chrono::Utc::now()
            .date_naive()
            .checked_add_signed(chrono::Duration::days(i64::from(days)))
            .unwrap_or(chrono::NaiveDate::MAX);
        let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {LEGACY_DOCUMENT_COLUMNS} FROM hr_employee_documents \
             WHERE business_id = ? AND expiry_date IS NOT NULL AND expiry_date <= ? \
               AND {OWN_EMPLOYEE_DOCUMENT} \
             ORDER BY expiry_date ASC, id ASC LIMIT ? OFFSET ?"
        )))
        .bind(business_id)
        .bind(cutoff)
        .bind(own_user_id)
        .bind(own_user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(legacy_other)?;
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(legacy_document_from_row(&row)?);
        }
        self.populate_legacy_employee_names(business_id, &mut records)
            .await?;
        if let Some(total) = total_from_page(records.len(), limit, offset) {
            return Ok((records, total));
        }
        let total_row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT COUNT(*) FROM hr_employee_documents \
             WHERE business_id = ? AND expiry_date IS NOT NULL AND expiry_date <= ? \
               AND {OWN_EMPLOYEE_DOCUMENT}"
        )))
        .bind(business_id)
        .bind(cutoff)
        .bind(own_user_id)
        .bind(own_user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(legacy_other)?;
        let total = total_row.try_get::<i64, _>(0).map_err(legacy_other)?;
        Ok((records, total))
    }

    async fn get_legacy_document(
        &self,
        business_id: i64,
        reader: DocumentReader,
        id: i64,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError> {
        let own_user_id = reader.own_user_id();
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {LEGACY_DOCUMENT_COLUMNS} FROM hr_employee_documents \
             WHERE business_id = ? AND id = ? AND {OWN_EMPLOYEE_DOCUMENT}"
        )))
        .bind(business_id)
        .bind(id)
        .bind(own_user_id)
        .bind(own_user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(legacy_other)?;
        match row {
            Some(row) => legacy_document_from_row(&row),
            None => Err(LegacyDocumentError::NotFound),
        }
    }

    async fn create_legacy_document(
        &self,
        business_id: i64,
        params: &LegacyCreateDocumentParams,
    ) -> Result<LegacyDocumentRecord, LegacyDocumentError> {
        let mut tx = self.pool.begin().await.map_err(legacy_other)?;
        let employee =
            sqlx::query("SELECT 1 FROM hr_employees WHERE id = ? AND business_id = ? LIMIT 1")
                .bind(params.employee_id)
                .bind(business_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(legacy_other)?;
        if employee.is_none() {
            return Err(LegacyDocumentError::NotFound);
        }
        let result = sqlx::query(
            "INSERT INTO hr_employee_documents \
               (owner_id, business_id, employee_id, document_type, title, storage_mode, \
                file_url, external_url, expiry_date, uploaded_by) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(params.employee_id)
        .bind(&params.document_type)
        .bind(&params.title)
        .bind(&params.storage_mode)
        .bind(optional(&params.file_url))
        .bind(optional(&params.external_url))
        .bind(params.expiry_date)
        .bind(params.uploaded_by)
        .execute(&mut *tx)
        .await
        .map_err(legacy_other)?;
        let id = result.last_insert_id() as i64;
        let row = sqlx::query(sqlx::AssertSqlSafe(format!(
            "SELECT {LEGACY_DOCUMENT_COLUMNS} FROM hr_employee_documents \
             WHERE business_id = ? AND id = ?"
        )))
        .bind(business_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(legacy_other)?;
        let Some(row) = row else {
            return Err(LegacyDocumentError::NotFound);
        };
        let record = legacy_document_from_row(&row)?;
        tx.commit().await.map_err(legacy_other)?;
        Ok(record)
    }

    async fn delete_legacy_document(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<(), LegacyDocumentError> {
        let result =
            sqlx::query("DELETE FROM hr_employee_documents WHERE business_id = ? AND id = ?")
                .bind(business_id)
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(legacy_other)?;
        if result.rows_affected() == 0 {
            return Err(LegacyDocumentError::NotFound);
        }
        Ok(())
    }
}

/// Takes the caller's user id twice: null reads everyone's documents.
const OWN_EMPLOYEE_DOCUMENT: &str = "(? IS NULL OR employee_id IN \
    (SELECT own.id FROM hr_employees AS own \
     WHERE own.business_id = hr_employee_documents.business_id AND own.user_id = ?))";

const LEGACY_DOCUMENT_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(employee_id AS SIGNED), document_type, title, \
    storage_mode, file_url, external_url, CAST(expiry_date AS CHAR), \
    CAST(uploaded_by AS SIGNED), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

fn legacy_other(error: impl std::fmt::Display) -> LegacyDocumentError {
    LegacyDocumentError::Other(error.to_string())
}

fn legacy_document_from_row(
    row: &sqlx::mysql::MySqlRow,
) -> Result<LegacyDocumentRecord, LegacyDocumentError> {
    let expiry_raw = row.try_get::<Option<String>, _>(9).map_err(legacy_other)?;
    let expiry_date = expiry_raw.and_then(|raw| NaiveDate::parse_from_str(&raw, "%Y-%m-%d").ok());
    Ok(LegacyDocumentRecord {
        id: row.try_get(0).map_err(legacy_other)?,
        owner_id: row.try_get(1).map_err(legacy_other)?,
        business_id: row.try_get(2).map_err(legacy_other)?,
        employee_id: row.try_get(3).map_err(legacy_other)?,
        document_type: row
            .try_get::<Option<String>, _>(4)
            .map_err(legacy_other)?
            .unwrap_or_default(),
        title: row
            .try_get::<Option<String>, _>(5)
            .map_err(legacy_other)?
            .unwrap_or_default(),
        storage_mode: row
            .try_get::<Option<String>, _>(6)
            .map_err(legacy_other)?
            .unwrap_or_default(),
        file_url: row
            .try_get::<Option<String>, _>(7)
            .map_err(legacy_other)?
            .unwrap_or_default(),
        external_url: row
            .try_get::<Option<String>, _>(8)
            .map_err(legacy_other)?
            .unwrap_or_default(),
        expiry_date,
        uploaded_by: row
            .try_get::<Option<i64>, _>(10)
            .map_err(legacy_other)?
            .unwrap_or(0),
        employee_name: String::new(),
        created_at: row.try_get(11).map_err(legacy_other)?,
        updated_at: row.try_get(12).map_err(legacy_other)?,
    })
}

impl SqlxDocumentRepository {
    async fn populate_legacy_employee_names(
        &self,
        business_id: i64,
        records: &mut [LegacyDocumentRecord],
    ) -> Result<(), LegacyDocumentError> {
        if records.is_empty() {
            return Ok(());
        }
        let mut ids = Vec::new();
        for record in records.iter() {
            if !ids.contains(&record.employee_id) {
                ids.push(record.employee_id);
            }
        }
        let placeholders = vec!["?"; ids.len()].join(",");
        let sql = format!(
            "SELECT CAST(id AS SIGNED), TRIM(CONCAT(first_name, ' ', last_name)) \
             FROM hr_employees WHERE business_id = ? AND id IN ({placeholders})"
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(business_id);
        for id in &ids {
            query = query.bind(*id);
        }
        let rows = query.fetch_all(&self.pool).await.map_err(legacy_other)?;
        let mut names = std::collections::HashMap::new();
        for row in rows {
            let id = row.try_get::<i64, _>(0).map_err(legacy_other)?;
            let name = row
                .try_get::<Option<String>, _>(1)
                .map_err(legacy_other)?
                .unwrap_or_default();
            names.insert(id, name);
        }
        for record in records.iter_mut() {
            if let Some(name) = names.get(&record.employee_id) {
                record.employee_name = name.clone();
            }
        }
        Ok(())
    }
}
