use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CustomerRepository;
use crate::domain::{Customer, CustomerError};

#[derive(Clone)]
pub struct SqlxCustomerRepository {
    pool: MySqlPool,
}

impl SqlxCustomerRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn customer_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Customer, CustomerError> {
    Ok(Customer {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| CustomerError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| CustomerError::Other(e.to_string()))?,
        name: row
            .try_get::<String, _>(2)
            .map_err(|e| CustomerError::Other(e.to_string()))?,
        email: row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| CustomerError::Other(e.to_string()))?
            .unwrap_or_default(),
        phone: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| CustomerError::Other(e.to_string()))?
            .unwrap_or_default(),
        total_tickets: row
            .try_get::<Option<i32>, _>(6)
            .map_err(|e| CustomerError::Other(e.to_string()))?
            .unwrap_or(0),
        last_ticket_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| CustomerError::Other(e.to_string()))?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| CustomerError::Other(e.to_string()))?,
    })
}

#[async_trait]
impl CustomerRepository for SqlxCustomerRepository {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Customer>, i64), CustomerError> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = i64::from(page - 1) * i64::from(page_size);
        let total_row = sqlx::query("SELECT COUNT(*) FROM support_customers WHERE business_id = ?")
            .bind(business_id)
            .fetch_one(&self.pool)
            .await
            .map_err(|error| CustomerError::Other(error.to_string()))?;
        let total = total_row
            .try_get::<i64, _>(0)
            .map_err(|e| CustomerError::Other(e.to_string()))?;
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), name, email, phone, \
                    customer_id, total_tickets, CAST(last_ticket_at AS DATETIME) AS last_ticket_at, CAST(created_at AS DATETIME) AS created_at \
             FROM support_customers WHERE business_id = ? \
             ORDER BY created_at DESC LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(i64::from(page_size))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| CustomerError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(customer_from_row(row)?);
        }
        Ok((items, total))
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Customer, CustomerError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), name, email, phone, \
                    customer_id, total_tickets, CAST(last_ticket_at AS DATETIME) AS last_ticket_at, CAST(created_at AS DATETIME) AS created_at \
             FROM support_customers WHERE business_id = ? AND id = ?",
        )
        .bind(business_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| CustomerError::Other(error.to_string()))?;
        match row {
            Some(row) => customer_from_row(&row),
            None => Err(CustomerError::NotFound),
        }
    }
}
