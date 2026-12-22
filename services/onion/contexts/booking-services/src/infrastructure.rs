use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::BookingServiceRepository;
use crate::domain::{format_money_cents, money_from_string, BookingService, BookingServiceInput};

#[derive(Clone)]
pub struct SqlxBookingServiceRepository {
    pool: MySqlPool,
}

impl SqlxBookingServiceRepository {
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

#[async_trait]
impl BookingServiceRepository for SqlxBookingServiceRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<BookingService>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(owner_id AS SIGNED), CAST(business_id AS SIGNED), \
                    name, description, duration_minutes, CAST(price AS CHAR), color, \
                    CAST(is_active AS SIGNED), CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM booking_services WHERE business_id = ? ORDER BY name ASC, id ASC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let price_cents = row
                .try_get::<Option<String>, _>(6)
                .map_err(|e| e.to_string())?
                .and_then(|raw| money_from_string(&raw))
                .unwrap_or(0);
            items.push(BookingService {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                name: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                description: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                duration_minutes: row
                    .try_get::<Option<i32>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                price_cents,
                color: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                is_active: row
                    .try_get::<Option<i64>, _>(8)
                    .map_err(|e| e.to_string())?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| e.to_string())?,
                updated_at: row
                    .try_get::<Option<NaiveDateTime>, _>(10)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(items)
    }

    async fn create(&self, business_id: i64, input: &BookingServiceInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO booking_services \
               (owner_id, business_id, name, description, duration_minutes, price, color, is_active) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(input.duration_minutes)
        .bind(format_money_cents(input.price_cents))
        .bind(optional(&input.color))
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
        input: &BookingServiceInput,
    ) -> Result<(), String> {
        sqlx::query(
            "UPDATE booking_services SET name = ?, description = ?, duration_minutes = ?, \
                    price = ?, color = ?, is_active = ? WHERE business_id = ? AND id = ?",
        )
        .bind(&input.name)
        .bind(optional(&input.description))
        .bind(input.duration_minutes)
        .bind(format_money_cents(input.price_cents))
        .bind(optional(&input.color))
        .bind(input.is_active)
        .bind(business_id)
        .bind(id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        sqlx::query("DELETE FROM booking_services WHERE business_id = ? AND id = ?")
            .bind(business_id)
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}
