use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ComboRepository;
use crate::domain::{Combo, ComboError, ComboInput};

#[derive(Clone)]
pub struct SqlxComboRepository {
    pool: MySqlPool,
}

impl SqlxComboRepository {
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

fn items_to_json(value: &str) -> &str {
    if value.is_empty() {
        "[]"
    } else {
        value
    }
}

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

#[async_trait]
impl ComboRepository for SqlxComboRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Combo>, ComboError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, description, CAST(price AS CHAR), CAST(items AS CHAR), \
                    CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM pos_combos WHERE business_id = ? ORDER BY name LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ComboError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let price = row
                .try_get::<Option<String>, _>(5)
                .map_err(|e| ComboError::Other(e.to_string()))?
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.0);
            items.push(Combo {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
                name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
                description: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| ComboError::Other(e.to_string()))?
                    .unwrap_or_default(),
                price,
                items: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| ComboError::Other(e.to_string()))?
                    .unwrap_or_default(),
                is_active: row
                    .try_get::<Option<i64>, _>(7)
                    .map_err(|e| ComboError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| ComboError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ComboInput,
    ) -> Result<i64, ComboError> {
        let result = sqlx::query(
            "INSERT INTO pos_combos \
               (owner_id, business_id, name, description, price, items, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(format_price(input.price))
        .bind(items_to_json(&input.items))
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| ComboError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ComboInput,
    ) -> Result<(), ComboError> {
        let result = sqlx::query(
            "UPDATE pos_combos SET name = ?, description = ?, price = ?, items = ?, is_active = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(format_price(input.price))
        .bind(items_to_json(&input.items))
        .bind(input.is_active)
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| ComboError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(ComboError::NotFound);
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ComboError> {
        let result = sqlx::query("DELETE FROM pos_combos WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| ComboError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(ComboError::NotFound);
        }
        Ok(())
    }
}
