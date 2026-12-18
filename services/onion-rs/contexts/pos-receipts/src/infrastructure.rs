use async_trait::async_trait;
use chrono::{Duration, NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ReceiptRepository;
use crate::domain::{zero_datetime, Receipt};

const RECEIPT_COLUMNS: &str = "CAST(id AS SIGNED), order_number, customer_name, \
    CAST(total AS CHAR), payment_method, paid_at, created_at, CAST(business_id AS SIGNED)";
const RECEIPT_FILTER: &str =
    "(payment_status = 'paid' OR ((session_id IS NULL OR type = 'online') \
    AND status NOT IN ('cancelled', 'voided')))";

#[derive(Clone)]
pub struct SqlxReceiptRepository {
    pool: MySqlPool,
}

impl SqlxReceiptRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn parse_time(value: &str) -> NaiveDateTime {
    if value.is_empty() {
        return zero_datetime();
    }
    match NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        Ok(date) => date.and_hms_opt(0, 0, 0).unwrap_or_else(zero_datetime),
        Err(error) => {
            eprintln!("failed to parse receipt date filter: {value:?}: {error}");
            zero_datetime()
        }
    }
}

fn parse_total(raw: Option<String>) -> f64 {
    raw.and_then(|value| value.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn map_receipt_row(row: &sqlx::mysql::MySqlRow) -> Result<Receipt, String> {
    let paid_at = row
        .try_get::<Option<NaiveDateTime>, _>(5)
        .map_err(|error| error.to_string())?;
    let created_at = row
        .try_get::<Option<NaiveDateTime>, _>(6)
        .map_err(|error| error.to_string())?;
    let timestamp = if paid_at.is_some() {
        paid_at
    } else {
        created_at
    };
    let mut payment_method = row
        .try_get::<Option<String>, _>(4)
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    if payment_method.is_empty() {
        payment_method = "online".to_string();
    }
    Ok(Receipt {
        id: row.try_get(0).map_err(|error| error.to_string())?,
        order_number: row.try_get(1).map_err(|error| error.to_string())?,
        customer_name: row
            .try_get::<Option<String>, _>(2)
            .map_err(|error| error.to_string())?
            .unwrap_or_default(),
        total: parse_total(row.try_get(3).map_err(|error| error.to_string())?),
        payment_method,
        paid_at: timestamp,
        business_id: row.try_get(7).map_err(|error| error.to_string())?,
    })
}

#[async_trait]
impl ReceiptRepository for SqlxReceiptRepository {
    async fn list(
        &self,
        business_id: i64,
        date_from: &str,
        date_to: &str,
    ) -> Result<Vec<Receipt>, String> {
        let mut sql = format!(
            "SELECT {RECEIPT_COLUMNS} FROM pos_orders \
             WHERE business_id = ? AND {RECEIPT_FILTER}"
        );
        let has_from = !date_from.is_empty();
        let has_to = !date_to.is_empty();
        if has_from && has_to {
            sql.push_str(
                " AND COALESCE(paid_at, created_at) >= ? AND COALESCE(paid_at, created_at) < ?",
            );
        } else if has_from {
            sql.push_str(" AND COALESCE(paid_at, created_at) >= ?");
        } else if has_to {
            sql.push_str(" AND COALESCE(paid_at, created_at) < ?");
        }
        sql.push_str(" ORDER BY COALESCE(paid_at, created_at) DESC, id DESC LIMIT 500");

        let mut query = sqlx::query(&sql).bind(business_id);
        if has_from && has_to {
            let end = parse_time(date_to)
                .checked_add_signed(Duration::days(1))
                .unwrap_or_else(zero_datetime);
            query = query.bind(parse_time(date_from)).bind(end);
        } else if has_from {
            query = query.bind(parse_time(date_from));
        } else if has_to {
            let end = parse_time(date_to)
                .checked_add_signed(Duration::days(1))
                .unwrap_or_else(zero_datetime);
            query = query.bind(end);
        }
        let rows = query
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let mut receipts = Vec::with_capacity(rows.len());
        for row in rows {
            receipts.push(map_receipt_row(&row)?);
        }
        Ok(receipts)
    }

    async fn get(&self, business_id: i64, id: i64) -> Result<Option<Receipt>, String> {
        let sql = format!(
            "SELECT {RECEIPT_COLUMNS} FROM pos_orders \
             WHERE id = ? AND business_id = ? AND {RECEIPT_FILTER}"
        );
        let row = sqlx::query(&sql)
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        match row {
            Some(row) => map_receipt_row(&row).map(Some),
            None => Ok(None),
        }
    }
}
