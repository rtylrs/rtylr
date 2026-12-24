use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ModifierRepository;
use crate::domain::{Modifier, ModifierError, ModifierInput};

#[derive(Clone)]
pub struct SqlxModifierRepository {
    pool: MySqlPool,
}

impl SqlxModifierRepository {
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

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

fn parse_cents(raw: Option<String>) -> i64 {
    raw.and_then(|value| onion_platform::money::from_string(&value))
        .unwrap_or(0)
}

#[async_trait]
impl ModifierRepository for SqlxModifierRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Modifier>, ModifierError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), name, \
                    CAST(price_delta AS CHAR), group_name, CAST(is_required AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM pos_modifiers WHERE business_id = ? ORDER BY group_name, name",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| ModifierError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Modifier {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| ModifierError::Other(e.to_string()))?,
                owner_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| ModifierError::Other(e.to_string()))?,
                business_id,
                name: row
                    .try_get::<String, _>(2)
                    .map_err(|e| ModifierError::Other(e.to_string()))?,
                price_delta_cents: parse_cents(
                    row.try_get::<Option<String>, _>(3)
                        .map_err(|e| ModifierError::Other(e.to_string()))?,
                ),
                group_name: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| ModifierError::Other(e.to_string()))?
                    .unwrap_or_default(),
                is_required: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| ModifierError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| ModifierError::Other(e.to_string()))?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| ModifierError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ModifierInput,
    ) -> Result<i64, ModifierError> {
        let result = sqlx::query(
            "INSERT INTO pos_modifiers \
               (owner_id, business_id, name, price_delta, group_name, is_required) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(format_price(input.price_delta))
        .bind(optional(&input.group_name))
        .bind(input.is_required)
        .execute(&self.pool)
        .await
        .map_err(|error| ModifierError::Other(error.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ModifierInput,
    ) -> Result<(), ModifierError> {
        let result = sqlx::query(
            "UPDATE pos_modifiers SET name = ?, price_delta = ?, group_name = ?, is_required = ? \
             WHERE id = ? AND business_id = ?",
        )
        .bind(&input.name)
        .bind(format_price(input.price_delta))
        .bind(optional(&input.group_name))
        .bind(input.is_required)
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| ModifierError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(ModifierError::NotFound);
        }
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ModifierError> {
        let result = sqlx::query("DELETE FROM pos_modifiers WHERE id = ? AND business_id = ?")
            .bind(id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| ModifierError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(ModifierError::NotFound);
        }
        Ok(())
    }
}
