use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::LoyaltyRepository;
use crate::domain::{LoyaltyConfig, LoyaltyError, LoyaltyTransaction, UpdateLoyaltyConfigInput};

#[derive(Clone)]
pub struct SqlxLoyaltyRepository {
    pool: MySqlPool,
}

impl SqlxLoyaltyRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

async fn release_named_lock(
    tx: &mut sqlx::Transaction<'_, sqlx::MySql>,
    name: &str,
) -> Result<(), LoyaltyError> {
    let row = sqlx::query("SELECT RELEASE_LOCK(?)")
        .bind(name)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
    let released = row
        .try_get::<Option<i64>, _>(0)
        .map_err(|e| LoyaltyError::Other(e.to_string()))?;
    if released != Some(1) {
        return Err(LoyaltyError::Other(format!(
            "mysql lock {name:?} was not held by this connection"
        )));
    }
    Ok(())
}

#[async_trait]
impl LoyaltyRepository for SqlxLoyaltyRepository {
    async fn get_config(&self, business_id: i64) -> Result<LoyaltyConfig, LoyaltyError> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(is_enabled AS SIGNED), CAST(points_per_dollar AS CHAR), \
                    CAST(redemption_rate AS CHAR), CAST(min_redeem_points AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM pos_loyalty_config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(LoyaltyError::ConfigNotFound);
        };
        let points_per_dollar = row
            .try_get::<Option<String>, _>(3)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        let redemption_rate = row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        Ok(LoyaltyConfig {
            id: row
                .try_get::<i64, _>(0)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?,
            business_id: row
                .try_get::<i64, _>(1)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?,
            is_enabled: row
                .try_get::<Option<i64>, _>(2)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?
                .map(|value| value != 0)
                .unwrap_or(false),
            points_per_dollar,
            redemption_rate,
            min_redeem_points: row
                .try_get::<Option<i32>, _>(5)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?
                .unwrap_or(0),
            created_at: row
                .try_get::<Option<NaiveDateTime>, _>(6)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?,
            updated_at: row
                .try_get::<Option<NaiveDateTime>, _>(7)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?,
        })
    }

    async fn upsert_config(&self, input: &UpdateLoyaltyConfigInput) -> Result<(), LoyaltyError> {
        sqlx::query(
            "INSERT INTO pos_loyalty_config \
               (business_id, is_enabled, points_per_dollar, redemption_rate, min_redeem_points) \
             VALUES (?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE \
               is_enabled = VALUES(is_enabled), \
               points_per_dollar = VALUES(points_per_dollar), \
               redemption_rate = VALUES(redemption_rate), \
               min_redeem_points = VALUES(min_redeem_points)",
        )
        .bind(input.business_id)
        .bind(input.is_enabled)
        .bind(format!("{:.2}", input.points_per_dollar))
        .bind(format!("{:.4}", input.redemption_rate))
        .bind(input.min_redeem_points)
        .execute(&self.pool)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        Ok(())
    }

    async fn list_transactions(
        &self,
        business_id: i64,
        customer_id: i64,
    ) -> Result<Vec<LoyaltyTransaction>, LoyaltyError> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(customer_id AS SIGNED), order_id, type, points, balance_after, note, \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM pos_loyalty_transactions \
             WHERE business_id = ? AND customer_id = ? \
             ORDER BY pos_loyalty_transactions.created_at DESC LIMIT 100",
        )
        .bind(business_id)
        .bind(customer_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let mut transactions = Vec::with_capacity(rows.len());
        for row in rows {
            transactions.push(LoyaltyTransaction {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                business_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                customer_id: row
                    .try_get::<i64, _>(2)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                order_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                transaction_type: row
                    .try_get::<String, _>(4)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                points: row
                    .try_get::<i32, _>(5)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                balance_after: row
                    .try_get::<i32, _>(6)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                note: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| LoyaltyError::Other(e.to_string()))?,
            });
        }
        Ok(transactions)
    }

    async fn get_balance(&self, business_id: i64, customer_id: i64) -> Result<i32, LoyaltyError> {
        let row = sqlx::query(
            "SELECT COALESCE( \
               (SELECT balance_after FROM pos_loyalty_transactions \
                WHERE business_id = ? AND customer_id = ? \
                ORDER BY id DESC LIMIT 1), 0)",
        )
        .bind(business_id)
        .bind(customer_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let value = row
            .try_get::<Option<i64>, _>(0)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?
            .unwrap_or(0);
        Ok(value as i32)
    }

    async fn get_paid_order_total(
        &self,
        business_id: i64,
        customer_id: i64,
        order_id: i64,
    ) -> Result<f64, LoyaltyError> {
        let row = sqlx::query(
            "SELECT CAST(total AS CHAR) FROM pos_orders \
             WHERE business_id = ? AND id = ? AND customer_id = ? \
               AND payment_status = 'paid' LIMIT 1",
        )
        .bind(business_id)
        .bind(order_id)
        .bind(customer_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(LoyaltyError::OrderNotPaid);
        };
        let total = row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?
            .unwrap_or_else(|| "0".to_string());
        Ok(total.parse::<f64>().unwrap_or(0.0))
    }

    async fn create_balance_transaction(
        &self,
        business_id: i64,
        customer_id: i64,
        order_id: Option<i64>,
        transaction_type: &str,
        points: i32,
        note: &str,
    ) -> Result<i64, LoyaltyError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let lock_name = format!("pos_loyalty:{business_id}:{customer_id}");
        let lock_row = sqlx::query("SELECT GET_LOCK(?, 5)")
            .bind(&lock_name)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        let acquired = lock_row
            .try_get::<Option<i64>, _>(0)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?;
        if acquired != Some(1) {
            return Err(LoyaltyError::Other(
                "could not lock loyalty balance".to_string(),
            ));
        }
        let current_row = sqlx::query(
            "SELECT COALESCE((SELECT balance_after FROM pos_loyalty_transactions \
             WHERE business_id = ? AND customer_id = ? ORDER BY id DESC LIMIT 1), 0)",
        )
        .bind(business_id)
        .bind(customer_id)
        .fetch_one(&mut *tx)
        .await;
        let current_row = match current_row {
            Ok(row) => row,
            Err(error) => {
                let _ = release_named_lock(&mut tx, &lock_name).await;
                return Err(LoyaltyError::Other(error.to_string()));
            }
        };
        let current = current_row
            .try_get::<Option<i64>, _>(0)
            .map_err(|e| LoyaltyError::Other(e.to_string()))?
            .unwrap_or(0) as i32;
        if transaction_type == "earn" {
            let order_id_value = order_id.unwrap_or(0);
            let exists_row = sqlx::query(
                "SELECT EXISTS( \
                   SELECT 1 FROM pos_loyalty_transactions \
                   WHERE business_id = ? AND customer_id = ? AND order_id = ? AND type = 'earn' \
                 )",
            )
            .bind(business_id)
            .bind(customer_id)
            .bind(order_id_value)
            .fetch_one(&mut *tx)
            .await;
            let exists_row = match exists_row {
                Ok(row) => row,
                Err(error) => {
                    let _ = release_named_lock(&mut tx, &lock_name).await;
                    return Err(LoyaltyError::Other(error.to_string()));
                }
            };
            let exists = exists_row
                .try_get::<i64, _>(0)
                .map_err(|e| LoyaltyError::Other(e.to_string()))?;
            if exists == 1 {
                let _ = release_named_lock(&mut tx, &lock_name).await;
                return Err(LoyaltyError::OrderAlreadyEarned);
            }
        } else if current.saturating_add(points) < 0 {
            let _ = release_named_lock(&mut tx, &lock_name).await;
            return Err(LoyaltyError::InsufficientPoints);
        }
        let new_balance = current + points;
        let result = sqlx::query(
            "INSERT INTO pos_loyalty_transactions \
               (business_id, customer_id, order_id, type, points, balance_after, note) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(customer_id)
        .bind(order_id)
        .bind(transaction_type)
        .bind(points)
        .bind(new_balance)
        .bind(note)
        .execute(&mut *tx)
        .await;
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                let _ = release_named_lock(&mut tx, &lock_name).await;
                return Err(LoyaltyError::Other(error.to_string()));
            }
        };
        let id = result.last_insert_id() as i64;
        release_named_lock(&mut tx, &lock_name).await?;
        tx.commit()
            .await
            .map_err(|error| LoyaltyError::Other(error.to_string()))?;
        Ok(id)
    }
}
