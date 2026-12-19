use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::Row;

use crate::application::BrandRepository;
use crate::domain::{Brand, BrandInput};

#[derive(Clone)]
pub struct SqlxBrandRepository {
    pool: MySqlPool,
}

impl SqlxBrandRepository {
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

fn brand_from_row(row: &MySqlRow) -> Result<Brand, String> {
    Ok(Brand {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        logo_url: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        product_count: row.try_get::<i64, _>(6).map_err(|e| e.to_string())?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| e.to_string())?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| e.to_string())?,
    })
}

#[async_trait]
impl BrandRepository for SqlxBrandRepository {
    async fn list_brands(&self, business_id: i64) -> Result<Vec<Brand>, String> {
        let rows = sqlx::query(
            "WITH brand_page AS ( \
                 SELECT b.id, b.owner_id, b.business_id, b.name, b.logo_url, b.description, \
                        CAST(b.created_at AS DATETIME) AS created_at, CAST(b.updated_at AS DATETIME) AS updated_at \
                 FROM erp_brands b \
                 WHERE b.business_id = ? \
             ), product_counts AS ( \
                 SELECT p.brand_id, COUNT(*) AS product_count \
                 FROM erp_products p FORCE INDEX (idx_erp_products_business_brand) \
                 JOIN brand_page b ON b.id = p.brand_id AND b.business_id = p.business_id \
                 GROUP BY p.brand_id \
             ) \
             SELECT CAST(b.id AS SIGNED), CAST(b.owner_id AS SIGNED), \
                    CAST(b.business_id AS SIGNED), b.name, b.logo_url, b.description, \
                    CAST(COALESCE(pc.product_count, 0) AS SIGNED), \
                    CAST(b.created_at AS DATETIME) AS created_at, CAST(b.updated_at AS DATETIME) AS updated_at \
             FROM brand_page b \
             LEFT JOIN product_counts pc ON pc.brand_id = b.id \
             ORDER BY b.name ASC, b.id ASC",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut brands = Vec::with_capacity(rows.len());
        for row in rows {
            brands.push(brand_from_row(&row)?);
        }
        Ok(brands)
    }

    async fn list_brands_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Brand>, String> {
        let rows = sqlx::query(
            "WITH brand_page AS ( \
                 SELECT b.id, b.owner_id, b.business_id, b.name, b.logo_url, b.description, \
                        CAST(b.created_at AS DATETIME) AS created_at, CAST(b.updated_at AS DATETIME) AS updated_at \
                 FROM erp_brands b \
                 WHERE b.business_id = ? \
                 ORDER BY b.name ASC, b.id ASC \
                 LIMIT ? OFFSET ? \
             ), product_counts AS ( \
                 SELECT p.brand_id, COUNT(*) AS product_count \
                 FROM erp_products p FORCE INDEX (idx_erp_products_business_brand) \
                 JOIN brand_page b ON b.id = p.brand_id AND b.business_id = p.business_id \
                 GROUP BY p.brand_id \
             ) \
             SELECT CAST(b.id AS SIGNED), CAST(b.owner_id AS SIGNED), \
                    CAST(b.business_id AS SIGNED), b.name, b.logo_url, b.description, \
                    CAST(COALESCE(pc.product_count, 0) AS SIGNED), \
                    CAST(b.created_at AS DATETIME) AS created_at, CAST(b.updated_at AS DATETIME) AS updated_at \
             FROM brand_page b \
             LEFT JOIN product_counts pc ON pc.brand_id = b.id \
             ORDER BY b.name ASC, b.id ASC",
        )
        .bind(business_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut brands = Vec::with_capacity(rows.len());
        for row in rows {
            brands.push(brand_from_row(&row)?);
        }
        Ok(brands)
    }

    async fn count_brands(&self, business_id: i64) -> Result<i64, String> {
        let row = sqlx::query("SELECT COUNT(*) FROM erp_brands WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        row.try_get::<i64, _>(0).map_err(|error| error.to_string())
    }

    async fn create_brand(&self, business_id: i64, input: &BrandInput) -> Result<i64, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        let result = sqlx::query(
            "INSERT INTO erp_brands (owner_id, business_id, name, logo_url, description) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.logo_url))
        .bind(optional(&input.description))
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        let id = result.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(id)
    }

    async fn update_brand(
        &self,
        business_id: i64,
        id: i64,
        input: &BrandInput,
    ) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE erp_brands SET name = ?, logo_url = ?, description = ? \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.logo_url))
        .bind(optional(&input.description))
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete_brand(&self, business_id: i64, id: i64) -> Result<(), String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM erp_brands WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
        tx.commit().await.map_err(|error| error.to_string())?;
        Ok(())
    }
}
