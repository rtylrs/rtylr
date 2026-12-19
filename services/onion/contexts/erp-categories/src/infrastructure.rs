use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::CategoryRepository;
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
             ORDER BY name ASC, id ASC \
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
             ORDER BY name ASC, id ASC \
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
    ) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO erp_categories (owner_id, business_id, name, description) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn update_category(
        &self,
        business_id: i64,
        id: i64,
        input: &CategoryInput,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE erp_categories SET name = ?, description = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete_category(&self, business_id: i64, id: i64) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM erp_categories WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}
