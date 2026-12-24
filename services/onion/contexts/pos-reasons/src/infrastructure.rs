use async_trait::async_trait;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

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

        if !input.reasons.is_empty() {
            let mut insert = QueryBuilder::<MySql>::new(
                "INSERT INTO pos_reason_list_items (business_id, list_id, position, code, label) ",
            );
            insert.push_values(
                input.reasons.iter().enumerate(),
                |mut row, (position, reason)| {
                    row.push_bind(input.business_id)
                        .push_bind(list_id)
                        .push_bind(position as i64)
                        .push("NULLIF(")
                        .push_bind_unseparated(&reason.code)
                        .push_unseparated(", '')")
                        .push("NULLIF(")
                        .push_bind_unseparated(&reason.label)
                        .push_unseparated(", '')");
                },
            );
            insert
                .build()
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
            "SELECT CAST(COALESCE(code, '') AS CHAR), COALESCE(label, '') \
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

#[cfg(test)]
pub(crate) async fn isolated_repository() -> SqlxReasonRepository {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE test_lists LIKE pos_reason_lists;
                     ALTER TABLE test_lists RENAME TO pos_reason_lists;
                     CREATE TEMPORARY TABLE test_items LIKE pos_reason_list_items;
                     ALTER TABLE test_items RENAME TO pos_reason_list_items;",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    SqlxReasonRepository::new(pool)
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn saved_reasons_keep_their_order_and_blank_fields() {
    let repository = isolated_repository().await;
    let input = |base_version, reasons| SaveInput {
        business_id: 71,
        user_id: 9,
        kind: domain::KIND_VOID.into(),
        base_version,
        reasons,
    };
    let reason = |code: &str, label: &str| Reason {
        code: code.into(),
        label: label.into(),
    };
    let reasons = vec![
        reason("", "Zebra, 'quoted'"),
        reason("customer_left", ""),
        reason("", "Apple"),
    ];
    let saved = repository.save(&input(0, reasons.clone())).await.unwrap();
    assert_eq!((saved.version, &saved.reasons), (1, &reasons));
    let read = repository.get(71, domain::KIND_VOID).await.unwrap();
    assert_eq!((read.version, &read.reasons), (1, &reasons));
    assert!(matches!(
        repository.save(&input(0, reasons)).await,
        Err(ReasonError::VersionConflict)
    ));
    let cleared = repository.save(&input(1, vec![])).await.unwrap();
    assert_eq!(cleared.version, 2);
    assert!(cleared.reasons.is_empty());
}
