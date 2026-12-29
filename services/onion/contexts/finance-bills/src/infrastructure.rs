use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::money;
use sqlx::mysql::{MySqlPool, MySqlRow};
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::BillRepository;
use crate::domain::{
    parse_date_strict, validate_bill_status_transition, Bill, BillChange, BillError, BillInput,
};

const BILL_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), CAST(supplier_id AS SIGNED), \
    COALESCE(supplier_name, '') AS supplier_name, CAST(purchase_order_id AS SIGNED), \
    CAST(amount AS CHAR), currency, CAST(due_date AS CHAR), status, description, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME), \
    CAST(amount_paid AS CHAR), source_type";

#[derive(Clone)]
pub struct SqlxBillRepository {
    pool: MySqlPool,
}

impl SqlxBillRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn settle(
        &self,
        business_id: i64,
        id: i64,
        input: &BillInput,
        method: &str,
        paid_on: NaiveDate,
    ) -> Result<(), BillError> {
        let db_error = |e: sqlx::Error| BillError::Other(e.to_string());
        let mut tx = self.pool.begin().await.map_err(db_error)?;
        // Lock the bill before taking the remaining balance, including any prior POS payments.
        let locked = sqlx::query(
            "SELECT id FROM finance_bills WHERE business_id=? AND id=? \
             AND status IN ('pending','overdue') AND amount > amount_paid \
             AND amount=CAST(? AS DECIMAL(18,2)) AND currency=? FOR UPDATE",
        )
        .bind(business_id)
        .bind(id)
        .bind(money::format_cents(input.amount_cents))
        .bind(&input.currency)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?;
        if locked.is_none() {
            return Err(BillError::InvalidStatusTransition);
        }
        let timezone = sqlx::query_scalar::<_, Option<String>>(
            "SELECT timezone FROM businesses WHERE id = ?",
        )
        .bind(business_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db_error)?
        .flatten()
        .unwrap_or_default();
        crate::domain::validate_payment_date(paid_on, &timezone, chrono::Utc::now())?;
        sqlx::query(
            "INSERT INTO finance_bill_payments \
             (owner_id,business_id,bill_id,amount,applied_amount,currency,method,paid_on) \
             SELECT owner_id,business_id,id,amount-amount_paid,amount-amount_paid,currency,?,? \
             FROM finance_bills WHERE business_id=? AND id=?",
        )
        .bind(method)
        .bind(paid_on)
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        sqlx::query(
            "UPDATE finance_bills SET status='paid',amount_paid=amount WHERE business_id=? AND id=?",
        )
        .bind(business_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db_error)?;
        tx.commit().await.map_err(db_error)
    }
}

fn zero_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(1, 1, 1).unwrap_or_default()
}

fn parse_amount(raw: Option<String>) -> i64 {
    raw.and_then(|value| money::from_string(&value))
        .unwrap_or(0)
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn bill_from_row(row: &MySqlRow) -> Result<Bill, BillError> {
    let due_date_raw = row
        .try_get::<Option<String>, _>(8)
        .map_err(|e| BillError::Other(e.to_string()))?
        .unwrap_or_default();
    let due_date = parse_date_strict(&due_date_raw).unwrap_or_else(zero_date);
    Ok(Bill {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| BillError::Other(e.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| BillError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|e| BillError::Other(e.to_string()))?,
        supplier_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(|e| BillError::Other(e.to_string()))?
            .unwrap_or(0),
        supplier_name: row
            .try_get::<Option<String>, _>(4)
            .map_err(|e| BillError::Other(e.to_string()))?
            .unwrap_or_default(),
        purchase_order_id: row
            .try_get::<Option<i64>, _>(5)
            .map_err(|e| BillError::Other(e.to_string()))?,
        amount_cents: parse_amount(
            row.try_get::<Option<String>, _>(6)
                .map_err(|e| BillError::Other(e.to_string()))?,
        ),
        currency: row
            .try_get::<Option<String>, _>(7)
            .map_err(|e| BillError::Other(e.to_string()))?
            .unwrap_or_default(),
        due_date,
        status: row
            .try_get::<Option<String>, _>(9)
            .map_err(|e| BillError::Other(e.to_string()))?
            .unwrap_or_default(),
        description: row
            .try_get::<Option<String>, _>(10)
            .map_err(|e| BillError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(|e| BillError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|e| BillError::Other(e.to_string()))?,
        amount_paid_cents: parse_amount(
            row.try_get::<Option<String>, _>(13)
                .map_err(|e| BillError::Other(e.to_string()))?,
        ),
        source_type: row
            .try_get::<Option<String>, _>(14)
            .map_err(|e| BillError::Other(e.to_string()))?
            .filter(|source| !source.is_empty()),
    })
}

async fn validate_bill_references(
    pool: &MySqlPool,
    business_id: i64,
    purchase_order_id: Option<i64>,
) -> Result<(), BillError> {
    let Some(purchase_order_id) = purchase_order_id else {
        return Ok(());
    };
    if purchase_order_id <= 0 {
        return Err(BillError::ReferenceNotFound);
    }
    let row = sqlx::query(
        "SELECT EXISTS(SELECT 1 FROM erp_purchase_orders \
         WHERE business_id = ? AND id = ?) AS present",
    )
    .bind(business_id)
    .bind(purchase_order_id)
    .fetch_one(pool)
    .await
    .map_err(|e| BillError::Other(e.to_string()))?;
    let present = row
        .try_get::<i64, _>(0)
        .map_err(|e| BillError::Other(e.to_string()))?;
    if present != 1 {
        return Err(BillError::ReferenceNotFound);
    }
    Ok(())
}

fn merge_bill_input(input: &mut BillInput, current: &Bill) {
    if input.supplier_id == 0 {
        input.supplier_id = current.supplier_id;
    }
    if input.supplier_name.is_empty() {
        input.supplier_name = current.supplier_name.clone();
    }
    if input.purchase_order_id.is_none() {
        input.purchase_order_id = current.purchase_order_id;
    }
    if input.amount_cents == 0 {
        input.amount_cents = current.amount_cents;
    }
    if input.currency.is_empty() {
        input.currency = current.currency.clone();
    }
    if input.due_date.is_empty() {
        input.due_date = current.due_date.format("%Y-%m-%d").to_string();
    }
    if input.description.is_empty() {
        input.description = current.description.clone();
    }
}

async fn fetch_bills(
    pool: &MySqlPool,
    query: &str,
    business_id: i64,
) -> Result<Vec<Bill>, BillError> {
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(business_id)
        .fetch_all(pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
    let mut items = Vec::with_capacity(rows.len());
    for row in &rows {
        items.push(bill_from_row(row)?);
    }
    Ok(items)
}

#[async_trait]
impl BillRepository for SqlxBillRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<Bill>, BillError> {
        let query = format!(
            "SELECT {BILL_COLUMNS} FROM finance_bills WHERE business_id = ? \
             ORDER BY due_date ASC, id ASC LIMIT 500"
        );
        fetch_bills(&self.pool, &query, business_id).await
    }

    async fn list_paginated(
        &self,
        business_id: i64,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Bill>, BillError> {
        let query = format!(
            "SELECT {BILL_COLUMNS} FROM finance_bills WHERE business_id = ? \
             ORDER BY due_date ASC, id ASC LIMIT ? OFFSET ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(i64::from(limit))
            .bind(i64::from(offset))
            .fetch_all(&self.pool)
            .await
            .map_err(|e| BillError::Other(e.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(bill_from_row(row)?);
        }
        Ok(items)
    }

    async fn list_filtered(
        &self,
        business_id: i64,
        supplier_id: Option<i64>,
        purchase_order_id: Option<i64>,
        limit: i32,
        offset: i32,
    ) -> Result<Vec<Bill>, BillError> {
        let mut query = QueryBuilder::<MySql>::new(format!(
            "SELECT {BILL_COLUMNS} FROM finance_bills WHERE business_id = "
        ));
        query.push_bind(business_id);
        if let Some(id) = supplier_id {
            query.push(" AND supplier_id = ").push_bind(id);
        }
        if let Some(id) = purchase_order_id {
            query.push(" AND purchase_order_id = ").push_bind(id);
        }
        query
            .push(" ORDER BY due_date ASC, id ASC LIMIT ")
            .push_bind(limit)
            .push(" OFFSET ")
            .push_bind(offset);
        query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| BillError::Other(e.to_string()))?
            .iter()
            .map(bill_from_row)
            .collect()
    }

    async fn list_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<Vec<Bill>, BillError> {
        let query = format!(
            "SELECT {BILL_COLUMNS} FROM finance_bills \
             WHERE business_id = ? AND purchase_order_id = ? \
             ORDER BY due_date ASC, id ASC LIMIT 500"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(purchase_order_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| BillError::Other(e.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(bill_from_row(row)?);
        }
        Ok(items)
    }

    async fn count_by_purchase_order(
        &self,
        business_id: i64,
        purchase_order_id: i64,
    ) -> Result<i64, BillError> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM finance_bills \
             WHERE business_id = ? AND purchase_order_id = ?",
        )
        .bind(business_id)
        .bind(purchase_order_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        row.try_get::<i64, _>(0)
            .map_err(|e| BillError::Other(e.to_string()))
    }

    async fn sum_by_status(&self, business_id: i64, status: &str) -> Result<i64, BillError> {
        let row = sqlx::query(
            "SELECT CAST(COALESCE(SUM(CAST(amount AS DECIMAL(20,2))), 0) AS CHAR) \
             FROM finance_bills WHERE business_id = ? AND status = ?",
        )
        .bind(business_id)
        .bind(status)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        let raw = row
            .try_get::<Option<String>, _>(0)
            .map_err(|e| BillError::Other(e.to_string()))?;
        Ok(raw
            .and_then(|value| money::from_string(&value))
            .unwrap_or(0))
    }

    async fn count_by_status(&self, business_id: i64) -> Result<HashMap<String, i64>, BillError> {
        let rows = sqlx::query(
            "SELECT status, COUNT(*) AS cnt FROM finance_bills \
             WHERE business_id = ? \
               AND created_at >= DATE_SUB(UTC_TIMESTAMP(), INTERVAL 12 MONTH) \
             GROUP BY status",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        let mut counts = HashMap::new();
        for row in rows {
            let status = row
                .try_get::<Option<String>, _>(0)
                .map_err(|e| BillError::Other(e.to_string()))?
                .unwrap_or_default();
            let count = row
                .try_get::<i64, _>(1)
                .map_err(|e| BillError::Other(e.to_string()))?;
            counts.insert(status, count);
        }
        Ok(counts)
    }

    async fn get(&self, business_id: i64, id: i64) -> Result<Bill, BillError> {
        let query =
            format!("SELECT {BILL_COLUMNS} FROM finance_bills WHERE id = ? AND business_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| BillError::Other(e.to_string()))?;
        match row {
            Some(row) => bill_from_row(&row),
            None => Err(BillError::NotFound),
        }
    }

    async fn delete(&self, business_id: i64, id: i64) -> Result<(), BillError> {
        let bill = self.get(business_id, id).await?;
        if bill.is_paid() {
            return Err(BillError::PaidBillImmutable);
        }
        bill.check_delete()?;
        // The guards repeat in the statement, so a payment recorded since the
        // read above still keeps the bill.
        let result = sqlx::query(
            "DELETE FROM finance_bills WHERE id = ? AND business_id = ? AND status <> 'paid' \
               AND amount_paid = 0 AND source_type IS NULL",
        )
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            let bill = self.get(business_id, id).await?;
            if bill.is_paid() {
                return Err(BillError::PaidBillImmutable);
            }
            bill.check_delete()?;
            return Err(BillError::NotFound);
        }
        Ok(())
    }

    async fn create(&self, business_id: i64, input: &BillInput) -> Result<i64, BillError> {
        validate_bill_references(&self.pool, business_id, input.purchase_order_id).await?;
        if input.supplier_id != 0 {
            let mut conn = self.pool.acquire().await.map_err(|e| BillError::Other(e.to_string()))?;
            let name = onion_erp_suppliers::named::name_of(&mut conn, business_id, input.supplier_id)
                .await
                .map_err(|e| BillError::Other(e.to_string()))?;
            if name.is_none() {
                return Err(BillError::ReferenceNotFound);
            }
        }
        let status = if input.status.is_empty() {
            "pending".to_string()
        } else if input.status != "pending" {
            return Err(BillError::InvalidStatusTransition);
        } else {
            input.status.clone()
        };
        let currency = if input.currency.is_empty() {
            "USD".to_string()
        } else {
            input.currency.clone()
        };
        let due_date = parse_date_strict(&input.due_date)
            .ok_or_else(|| BillError::Other("due_date must be in YYYY-MM-DD format".to_string()))?;
        let supplier_id = if input.supplier_id != 0 {
            Some(input.supplier_id)
        } else {
            None
        };
        let amount = money::format_cents(input.amount_cents);
        let result = sqlx::query(
            "INSERT INTO finance_bills \
               (owner_id, business_id, supplier_id, supplier_name, purchase_order_id, \
                amount, currency, due_date, status, description) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(supplier_id)
        .bind(&input.supplier_name)
        .bind(input.purchase_order_id)
        .bind(amount)
        .bind(optional(&currency))
        .bind(due_date)
        .bind(optional(&status))
        .bind(optional(&input.description))
        .execute(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        Ok(result.last_insert_id() as i64)
    }

    async fn update(&self, business_id: i64, id: i64, input: &BillInput) -> Result<(), BillError> {
        let current = self.get(business_id, id).await?;
        if current.is_paid() {
            return Err(BillError::PaidBillImmutable);
        }
        let mut input = input.clone();
        let next_status = if input.status.is_empty() {
            current.status.clone()
        } else {
            input.status.clone()
        };
        validate_bill_status_transition(&current.status, &next_status)?;
        if let Some((method, day)) = &input.payment {
            if next_status != "paid" {
                return Err(BillError::InvalidStatusTransition);
            }
            return self.settle(business_id, id, &input, method, *day).await;
        }
        input.status = next_status;
        merge_bill_input(&mut input, &current);
        let change = BillChange {
            supplier_id: input.supplier_id,
            amount_cents: input.amount_cents,
            currency: &input.currency,
            status: &input.status,
        };
        current.check_change(&change)?;
        validate_bill_references(&self.pool, business_id, input.purchase_order_id).await?;

        let due_date = match parse_date_strict(&input.due_date) {
            Some(date) => date,
            None if input.due_date.is_empty() => zero_date(),
            None => {
                return Err(BillError::Other(
                    "due_date must be in YYYY-MM-DD format".to_string(),
                ))
            }
        };
        let supplier_id = if input.supplier_id != 0 {
            Some(input.supplier_id)
        } else {
            None
        };
        let amount = money::format_cents(input.amount_cents);
        // The guards repeat in the statement against what is stored now: the
        // amount stays at or above what is paid, and a till bill keeps the
        // amount and currency its journal entry posted and the supplier the
        // till named.
        let result = sqlx::query(
            "UPDATE finance_bills \
             SET supplier_id = ?, supplier_name = ?, purchase_order_id = ?, amount = ?, \
                 currency = ?, due_date = ?, status = ?, description = ? \
             WHERE id = ? AND business_id = ? AND status = ? AND status <> 'paid' \
               AND amount_paid <= ? \
               AND (source_type IS NULL OR (amount = ? AND currency <=> ? \
                 AND (COALESCE(supplier_id, 0) = 0 OR supplier_id <=> ?) \
                 AND NOT (? = 'paid' AND amount_paid < amount)))",
        )
        .bind(supplier_id)
        .bind(&input.supplier_name)
        .bind(input.purchase_order_id)
        .bind(&amount)
        .bind(optional(&input.currency))
        .bind(due_date)
        .bind(optional(&input.status))
        .bind(optional(&input.description))
        .bind(id)
        .bind(business_id)
        .bind(&current.status)
        .bind(&amount)
        .bind(&amount)
        .bind(optional(&input.currency))
        .bind(supplier_id)
        .bind(&input.status)
        .execute(&self.pool)
        .await
        .map_err(|e| BillError::Other(e.to_string()))?;
        if result.rows_affected() == 0 {
            self.get(business_id, id).await?.check_change(&change)?;
        }
        Ok(())
    }
}
