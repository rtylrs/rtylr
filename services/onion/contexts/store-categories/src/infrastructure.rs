use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::StoreCategoryRepository;
use crate::domain::{StoreCategory, StoreCategoryError, StoreCategoryInput};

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

fn optional_id(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn category_from_row(row: &sqlx::mysql::MySqlRow) -> Result<StoreCategory, StoreCategoryError> {
    Ok(StoreCategory {
        id: row
            .try_get::<i64, _>(0)
            .map_err(StoreCategoryError::other)?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(StoreCategoryError::other)?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(StoreCategoryError::other)?,
        name: row
            .try_get::<String, _>(3)
            .map_err(StoreCategoryError::other)?,
        slug: row
            .try_get::<Option<String>, _>(4)
            .map_err(StoreCategoryError::other)?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(5)
            .map_err(StoreCategoryError::other)?
            .unwrap_or_default(),
        image_url: row
            .try_get::<Option<String>, _>(6)
            .map_err(StoreCategoryError::other)?
            .unwrap_or_default(),
        parent_id: row
            .try_get::<Option<i64>, _>(7)
            .map_err(StoreCategoryError::other)?
            .unwrap_or_default(),
        sort_order: row
            .try_get::<Option<i32>, _>(8)
            .map_err(StoreCategoryError::other)?
            .map(i64::from)
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(StoreCategoryError::other)?,
    })
}

const SELECT_COLUMNS: &str = "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), name, slug, description, image_url, parent_id, sort_order, CAST(created_at AS DATETIME) AS created_at \
    FROM store_categories";

#[async_trait]
impl StoreCategoryRepository for SqlxCategoryRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<StoreCategory>, StoreCategoryError> {
        let query = format!(
            "{SELECT_COLUMNS} WHERE business_id = ? ORDER BY sort_order ASC, id ASC LIMIT 200"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(StoreCategoryError::other)?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(category_from_row(&row)?);
        }
        Ok(items)
    }

    async fn get_by_id(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<StoreCategory, StoreCategoryError> {
        let query = format!("{SELECT_COLUMNS} WHERE business_id = ? AND id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(StoreCategoryError::other)?;
        match row {
            Some(row) => category_from_row(&row),
            None => Err(StoreCategoryError::ParentNotFound),
        }
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreCategoryInput,
    ) -> Result<i64, StoreCategoryError> {
        let result = sqlx::query(
            "INSERT INTO store_categories \
               (owner_id, business_id, name, slug, description, image_url, parent_id, sort_order) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.slug))
        .bind(optional(&input.description))
        .bind(optional(&input.image_url))
        .bind(optional_id(input.parent_id))
        .bind(input.sort_order as i32)
        .execute(&self.pool)
        .await
        .map_err(StoreCategoryError::other)?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreCategoryInput,
    ) -> Result<(), StoreCategoryError> {
        sqlx::query(
            "UPDATE store_categories SET name = ?, slug = ?, description = ?, image_url = ?, \
                    parent_id = ?, sort_order = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.slug))
        .bind(optional(&input.description))
        .bind(optional(&input.image_url))
        .bind(optional_id(input.parent_id))
        .bind(input.sort_order as i32)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(StoreCategoryError::other)?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreCategoryError> {
        sqlx::query("DELETE FROM store_categories WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(StoreCategoryError::other)?;
        Ok(())
    }
}
