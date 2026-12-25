use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySql, MySqlPool, MySqlRow};
use sqlx::pool::PoolConnection;
use sqlx::{Connection, Row, Transaction};

use crate::application::{CategoryRepository, CategoryWriteError};
use crate::domain::{Category, CategoryInput};

#[derive(Clone)]
pub struct SqlxCategoryRepository {
    pool: MySqlPool,
}

impl SqlxCategoryRepository {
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

fn category_from_row(row: &MySqlRow) -> Result<Category, String> {
    Ok(Category {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        description: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(5)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(6)
            .map_err(|e| e.to_string())?,
    })
}

#[async_trait]
impl CategoryRepository for SqlxCategoryRepository {
    async fn list_categories(&self, business_id: i64) -> Result<Vec<Category>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), name, description, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM erp_categories \
             WHERE business_id = ? \
             ORDER BY position ASC, name ASC, id ASC \
             LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut categories = Vec::with_capacity(rows.len());
        for row in rows {
            categories.push(category_from_row(&row)?);
        }
        Ok(categories)
    }

    async fn list_categories_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Category>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
                    CAST(business_id AS SIGNED), name, description, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM erp_categories \
             WHERE business_id = ? \
             ORDER BY position ASC, name ASC, id ASC \
             LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut categories = Vec::with_capacity(rows.len());
        for row in rows {
            categories.push(category_from_row(&row)?);
        }
        Ok(categories)
    }

    async fn count_categories(&self, business_id: i64) -> Result<i64, String> {
        let row = sqlx::query("SELECT COUNT(*) FROM erp_categories WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        row.try_get::<i64, _>(0).map_err(|error| error.to_string())
    }

    async fn create_category(
        &self,
        business_id: i64,
        input: &CategoryInput,
    ) -> Result<i64, CategoryWriteError> {
        let mut lock = lock_names(&self.pool, business_id).await?;
        let created = async {
            let mut tx = lock.conn().begin().await?;
            if name_taken(&mut tx, business_id, &input.name, None).await? {
                return Err(CategoryWriteError::NameTaken);
            }
            // A business that has never reordered keeps every category at 0, so
            // it stays alphabetical. Once it has, a new category goes last.
            let last: Option<i32> = sqlx::query_scalar(
                "SELECT MAX(position) FROM erp_categories WHERE business_id = ?",
            )
            .bind(business_id)
            .fetch_one(&mut *tx)
            .await?;
            let position = match last {
                Some(last) if last > 0 => last + 1,
                _ => 0,
            };
            let result = sqlx::query(
                "INSERT INTO erp_categories (owner_id, business_id, name, description, position) \
                 VALUES (?, ?, ?, ?, ?)",
            )
            .bind(business_id)
            .bind(business_id)
            .bind(&input.name)
            .bind(optional(&input.description))
            .bind(position)
            .execute(&mut *tx)
            .await?;
            let id = result.last_insert_id() as i64;
            tx.commit().await?;
            Ok(id)
        }
        .await;
        lock.release(business_id).await;
        created
    }

    async fn update_category(
        &self,
        business_id: i64,
        id: i64,
        input: &CategoryInput,
    ) -> Result<(), CategoryWriteError> {
        let mut lock = lock_names(&self.pool, business_id).await?;
        let updated = async {
            let mut tx = lock.conn().begin().await?;
            let current_name = lock_category(&mut tx, business_id, id).await?;
            // Older data can already hold the same name twice, so a category that
            // keeps its name is saved without the check.
            if current_name != input.name
                && name_taken(&mut tx, business_id, &input.name, Some(id)).await?
            {
                return Err(CategoryWriteError::NameTaken);
            }
            sqlx::query(
                "UPDATE erp_categories SET name = ?, description = ? \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(&input.name)
            .bind(optional(&input.description))
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            Ok(())
        }
        .await;
        lock.release(business_id).await;
        updated
    }

    async fn delete_category(&self, business_id: i64, id: i64) -> Result<(), CategoryWriteError> {
        // Under the name lock too, so a reorder never sees a category vanish.
        let mut lock = lock_names(&self.pool, business_id).await?;
        let deleted = async {
            let mut tx = lock.conn().begin().await?;
            lock_category(&mut tx, business_id, id).await?;
            // There is no foreign key, so without this the products would point at
            // a category that no longer exists.
            sqlx::query(
                "UPDATE erp_products SET category_id = NULL \
                 WHERE business_id = ? AND category_id = ?",
            )
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("DELETE FROM erp_categories WHERE business_id = ? AND id = ?")
                .bind(business_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            Ok(())
        }
        .await;
        lock.release(business_id).await;
        deleted
    }

    async fn reorder_categories(
        &self,
        business_id: i64,
        ids: &[i64],
    ) -> Result<(), CategoryWriteError> {
        // Create, rename and delete take the same lock, so the set read here
        // cannot change before the commit.
        let mut lock = lock_names(&self.pool, business_id).await?;
        let reordered = async {
            let mut tx = lock.conn().begin().await?;
            let current: Vec<i64> = sqlx::query_scalar(
                "SELECT CAST(id AS SIGNED) FROM erp_categories WHERE business_id = ? ORDER BY id",
            )
            .bind(business_id)
            .fetch_all(&mut *tx)
            .await?;
            let mut sent = ids.to_vec();
            sent.sort_unstable();
            if sent != current {
                return Err(CategoryWriteError::ListChanged);
            }
            // Row locks are taken in id order, as product writes take theirs.
            let mut positions: Vec<(i64, i32)> = ids
                .iter()
                .zip(1..)
                .map(|(id, position)| (*id, position))
                .collect();
            positions.sort_unstable();
            for (id, position) in positions {
                sqlx::query(
                    "UPDATE erp_categories SET position = ?, updated_at = updated_at \
                     WHERE business_id = ? AND id = ?",
                )
                .bind(position)
                .bind(business_id)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            tx.commit().await?;
            Ok(())
        }
        .await;
        lock.release(business_id).await;
        reordered
    }
}

impl From<sqlx::Error> for CategoryWriteError {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

fn names_lock(business_id: i64) -> String {
    format!("erp_categories:names:{business_id}")
}

/// Takes the business's category name lock, so a name check and the write it
/// allows are not interleaved with another create or rename in that business.
/// There is no unique key: older data already holds duplicate names.
/// A waiter holds a pooled connection, so it gives up after 5 seconds.
async fn lock_names(pool: &MySqlPool, business_id: i64) -> Result<NamesLock, CategoryWriteError> {
    let mut lock = NamesLock(Some(pool.acquire().await?));
    let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 5)")
        .bind(names_lock(business_id))
        .fetch_one(&mut **lock.conn())
        .await?;
    if acquired != Some(1) {
        // Not held: the connection goes back to the pool as it is.
        lock.0.take();
        return Err(CategoryWriteError::Storage(format!(
            "timed out waiting for the category names of business {business_id}"
        )));
    }
    Ok(lock)
}

/// A pooled connection holding the business's name lock. The lock belongs to
/// the connection, so if this is dropped without `release` (the request was
/// cancelled, or a query failed) the connection is closed, which frees the
/// lock, instead of going back to the pool still holding it.
struct NamesLock(Option<PoolConnection<MySql>>);

impl NamesLock {
    fn conn(&mut self) -> &mut PoolConnection<MySql> {
        self.0
            .as_mut()
            .expect("the connection is kept until release")
    }

    /// Releases the lock once the write committed, so the next waiter sees it.
    /// The connection stays in `self` until the lock is known to be released,
    /// so a request dropped during this await still closes it.
    async fn release(mut self, business_id: i64) {
        let released: Result<Option<i64>, _> = sqlx::query_scalar("SELECT RELEASE_LOCK(?)")
            .bind(names_lock(business_id))
            .fetch_one(&mut **self.conn())
            .await;
        if matches!(released, Ok(Some(1))) {
            // Released: the connection goes back to the pool. Otherwise `Drop`
            // closes it.
            self.0.take();
        }
    }
}

impl Drop for NamesLock {
    fn drop(&mut self) {
        if let Some(conn) = self.0.as_mut() {
            conn.close_on_drop();
        }
    }
}

/// Locks the category and returns its current name.
async fn lock_category(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    id: i64,
) -> Result<String, CategoryWriteError> {
    sqlx::query_scalar(
        "SELECT name FROM erp_categories WHERE business_id = ? AND id = ? FOR UPDATE",
    )
    .bind(business_id)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(CategoryWriteError::NotFound)
}

/// Compares with the column's case-insensitive collation, as the POS groups by name.
async fn name_taken(
    tx: &mut Transaction<'_, MySql>,
    business_id: i64,
    name: &str,
    except_id: Option<i64>,
) -> Result<bool, CategoryWriteError> {
    let found = sqlx::query(
        "SELECT id FROM erp_categories \
         WHERE business_id = ? AND name = ? AND id <> ? LIMIT 1",
    )
    .bind(business_id)
    .bind(name)
    .bind(except_id.unwrap_or(0))
    .fetch_optional(&mut **tx)
    .await?;
    Ok(found.is_some())
}
