use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ShippingMethodRepository;
use crate::domain::{ShippingMethod, ShippingMethodInput};

#[derive(Clone)]
pub struct SqlxShippingMethodRepository {
    pool: MySqlPool,
}

impl SqlxShippingMethodRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn format_price(price: f64) -> String {
    format!("{price:.2}")
}

#[async_trait]
impl ShippingMethodRepository for SqlxShippingMethodRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<ShippingMethod>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, CAST(price AS CHAR), CAST(estimated_days AS SIGNED), \
                    CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at \
             FROM store_shipping_methods WHERE business_id = ? \
             ORDER BY name ASC, id ASC LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let price = row
                .try_get::<Option<String>, _>(4)
                .map_err(|e| e.to_string())?
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.0);
            items.push(ShippingMethod {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                price,
                estimated_days: row
                    .try_get::<Option<i32>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                is_active: row
                    .try_get::<Option<i64>, _>(6)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(7)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ShippingMethodInput,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO store_shipping_methods \
               (owner_id, business_id, name, price, estimated_days, is_active) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(format_price(input.price))
        .bind(input.estimated_days)
        .bind(input.is_active)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ShippingMethodInput,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE store_shipping_methods SET name = ?, price = ?, estimated_days = ?, \
                    is_active = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(format_price(input.price))
        .bind(input.estimated_days)
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM store_shipping_methods WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
