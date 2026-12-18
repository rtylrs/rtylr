use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CashMovementRepository;
use crate::domain::{CashMovement, CreateCashMovementInput};

#[derive(Clone)]
pub struct SqlxCashMovementRepository {
    pool: MySqlPool,
}

impl SqlxCashMovementRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_cents(raw: Option<String>) -> i64 {
    raw.and_then(|value| onion_platform::money::from_string(&value))
        .unwrap_or(0)
}

fn format_price(value: f64) -> String {
    format!("{value:.2}")
}

#[async_trait]
impl CashMovementRepository for SqlxCashMovementRepository {
    async fn list_by_session(
        &self,
        business_id: i64,
        session_id: i64,
    ) -> Result<Vec<CashMovement>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), CAST(branch_id AS SIGNED), \
                    terminal_id, CAST(session_id AS SIGNED), CAST(employee_id AS SIGNED), \
                    type, CAST(amount AS CHAR), reason, approved_by, created_at \
             FROM pos_cash_movements \
             WHERE business_id = ? AND session_id = ? \
             ORDER BY created_at DESC LIMIT 200",
        )
        .bind(business_id)
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut movements = Vec::with_capacity(rows.len());
        for row in rows {
            movements.push(CashMovement {
                id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
                branch_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
                terminal_id: row
                    .try_get::<Option<i64>, _>(3)
                    .map_err(|e| e.to_string())?,
                session_id: row.try_get::<i64, _>(4).map_err(|e| e.to_string())?,
                employee_id: row.try_get::<i64, _>(5).map_err(|e| e.to_string())?,
                movement_type: row.try_get::<String, _>(6).map_err(|e| e.to_string())?,
                amount_cents: parse_cents(
                    row.try_get::<Option<String>, _>(7)
                        .map_err(|e| e.to_string())?,
                ),
                reason: row
                    .try_get::<Option<String>, _>(8)
                    .map_err(|e| e.to_string())?,
                approved_by: row
                    .try_get::<Option<i64>, _>(9)
                    .map_err(|e| e.to_string())?,
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(10)
                    .map_err(|e| e.to_string())?,
            });
        }
        Ok(movements)
    }

    async fn create(&self, input: &CreateCashMovementInput) -> Result<i64, String> {
        let row = sqlx::query(
            "SELECT EXISTS( \
               SELECT 1 FROM pos_sessions \
               WHERE id = ? AND business_id = ? AND staff_id = ? AND status = 'open' \
             )",
        )
        .bind(input.session_id)
        .bind(input.business_id)
        .bind(input.employee_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let session_ok = row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
        if session_ok != 1 {
            return Err("cash movement requires the employee's open session".to_string());
        }
        let result = sqlx::query(
            "INSERT INTO pos_cash_movements \
               (business_id, branch_id, terminal_id, session_id, employee_id, type, amount, reason, approved_by) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.business_id)
        .bind(input.branch_id)
        .bind(input.terminal_id)
        .bind(input.session_id)
        .bind(input.employee_id)
        .bind(&input.movement_type)
        .bind(format_price(input.amount))
        .bind(input.reason.as_deref())
        .bind(input.approved_by)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }
}
