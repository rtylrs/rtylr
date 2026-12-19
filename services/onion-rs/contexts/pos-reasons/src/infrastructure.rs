use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ReasonRepository;
use crate::domain::{self, List, Reason, ReasonError, SaveInput, MAX_REASONS};

#[derive(Clone)]
pub struct SqlxReasonRepository {
    pool: MySqlPool,
}

impl SqlxReasonRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

async fn read_items(
    pool: &MySqlPool,
    business_id: i64,
    list_id: i64,
    kind: &str,
    version: i64,
) -> Result<List, ReasonError> {
    let rows = sqlx::query(
        "SELECT CAST(COALESCE(code, '') AS CHAR), COALESCE(label, '') \
         FROM pos_reason_list_items \
         WHERE business_id = ? AND list_id = ? \
         ORDER BY position \
         LIMIT ?",
    )
    .bind(business_id)
    .bind(list_id)
    .bind(MAX_REASONS as i64)
    .fetch_all(pool)
    .await
    .map_err(|error| ReasonError::Other(format!("read reasons: {error}")))?;
    let mut reasons = Vec::with_capacity(rows.len());
    for row in rows {
        reasons.push(Reason {
            code: row
                .try_get(0)
                .map_err(|error| ReasonError::Other(format!("scan reason: {error}")))?,
            label: row
                .try_get(1)
                .map_err(|error| ReasonError::Other(format!("scan reason: {error}")))?,
        });
    }
    Ok(List {
        kind: kind.to_string(),
        version,
        reasons,
    })
}

#[async_trait]
impl ReasonRepository for SqlxReasonRepository {
    async fn get(&self, business_id: i64, kind: &str) -> Result<List, ReasonError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(version AS SIGNED) \
             FROM pos_reason_lists \
             WHERE business_id = ? AND kind = ? \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(business_id)
        .bind(kind)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;
        let Some(row) = row else {
            return Ok(domain::defaults(kind));
        };
        let list_id: i64 = row
            .try_get(0)
            .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;
        let version: i64 = row
            .try_get(1)
            .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;
        read_items(&self.pool, business_id, list_id, kind, version).await
    }

    async fn save(&self, input: &SaveInput) -> Result<List, ReasonError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| ReasonError::Other(error.to_string()))?;
        let current = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COALESCE(MAX(version), 0) AS SIGNED) \
             FROM pos_reason_lists WHERE business_id = ? AND kind = ?",
        )
        .bind(input.business_id)
        .bind(&input.kind)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ReasonError::Other(format!("read reason list version: {error}")))?;
        if current != input.base_version {
            let _ = tx.rollback().await;
            return Err(ReasonError::VersionConflict);
        }

        let result = sqlx::query(
            "INSERT INTO pos_reason_lists (business_id, kind, version, created_by) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(input.business_id)
        .bind(&input.kind)
        .bind(current + 1)
        .bind(input.user_id)
        .execute(&mut *tx)
        .await;
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                let duplicate = error
                    .as_database_error()
                    .map(|database| database.is_unique_violation())
                    .unwrap_or(false);
                if duplicate {
                    return Err(ReasonError::VersionConflict);
                }
                return Err(ReasonError::Other(format!(
                    "insert reason list version: {error}"
                )));
            }
        };
        let list_id = result.last_insert_id() as i64;

        for (position, reason) in input.reasons.iter().enumerate() {
            sqlx::query(
                "INSERT INTO pos_reason_list_items (business_id, list_id, position, code, label) \
                 VALUES (?, ?, ?, NULLIF(?, ''), NULLIF(?, ''))",
            )
            .bind(input.business_id)
            .bind(list_id)
            .bind(position as i64)
            .bind(&reason.code)
            .bind(&reason.label)
            .execute(&mut *tx)
            .await
            .map_err(|error| ReasonError::Other(format!("insert reason: {error}")))?;
        }

        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(version AS SIGNED) \
             FROM pos_reason_lists \
             WHERE business_id = ? AND kind = ? \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(input.business_id)
        .bind(&input.kind)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;
        let saved_list_id: i64 = row
            .try_get(0)
            .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;
        let version: i64 = row
            .try_get(1)
            .map_err(|error| ReasonError::Other(format!("read reason list: {error}")))?;

        let rows = sqlx::query(
            "SELECT COALESCE(code, ''), COALESCE(label, '') \
             FROM pos_reason_list_items \
             WHERE business_id = ? AND list_id = ? \
             ORDER BY position \
             LIMIT ?",
        )
        .bind(input.business_id)
        .bind(saved_list_id)
        .bind(MAX_REASONS as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(|error| ReasonError::Other(format!("read reasons: {error}")))?;
        let mut reasons = Vec::with_capacity(rows.len());
        for item in rows {
            reasons.push(Reason {
                code: item
                    .try_get(0)
                    .map_err(|error| ReasonError::Other(format!("scan reason: {error}")))?,
                label: item
                    .try_get(1)
                    .map_err(|error| ReasonError::Other(format!("scan reason: {error}")))?,
            });
        }

        tx.commit()
            .await
            .map_err(|error| ReasonError::Other(format!("commit reason list: {error}")))?;
        Ok(List {
            kind: input.kind.clone(),
            version,
            reasons,
        })
    }
}
