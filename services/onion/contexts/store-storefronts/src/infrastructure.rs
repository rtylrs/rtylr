use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::StorefrontRepository;
use crate::domain::{Storefront, StorefrontError, StorefrontInput};

#[derive(Clone)]
pub struct SqlxStorefrontRepository {
    pool: MySqlPool,
}

impl SqlxStorefrontRepository {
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

#[async_trait]
impl StorefrontRepository for SqlxStorefrontRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Storefront>, StorefrontError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, domain, logo_url, theme_id, CAST(is_published AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM store_sites WHERE business_id = ? ORDER BY name ASC, id ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| StorefrontError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Storefront {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
                domain: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?
                    .unwrap_or_default(),
                logo_url: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?
                    .unwrap_or_default(),
                theme_id: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?
                    .unwrap_or(0),
                is_published: row
                    .try_get::<Option<i64>, _>(7)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| StorefrontError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &StorefrontInput,
    ) -> Result<i64, StorefrontError> {
        let result = sqlx::query(
            "INSERT INTO store_sites \
               (owner_id, business_id, name, domain, logo_url, theme_id, is_published) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(creator_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.domain))
        .bind(optional(&input.logo_url))
        .bind(optional_id(input.theme_id))
        .bind(input.is_published)
        .execute(&self.pool)
        .await
        .map_err(|error| StorefrontError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StorefrontInput,
    ) -> Result<(), StorefrontError> {
        sqlx::query(
            "UPDATE store_sites SET name = ?, domain = ?, logo_url = ?, theme_id = ?, \
                    is_published = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.domain))
        .bind(optional(&input.logo_url))
        .bind(optional_id(input.theme_id))
        .bind(input.is_published)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| StorefrontError::Other(error.to_string()))?;
        Ok(())
    }

    async fn theme_belongs_to_owner(
        &self,
        business_id: i64,
        theme_id: i64,
    ) -> Result<bool, StorefrontError> {
        let row = sqlx::query("SELECT COUNT(*) FROM store_themes WHERE id = ? AND business_id = ?")
            .bind(theme_id)
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| StorefrontError::Other(error.to_string()))?;
        let count = row
            .try_get::<i64, _>(0)
            .map_err(|e| StorefrontError::Other(e.to_string()))?;
        Ok(count > 0)
    }
}
