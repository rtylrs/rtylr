use async_trait::async_trait;
use chrono::{Duration, NaiveDate, NaiveDateTime};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ReceiptRepository;
use crate::domain::{zero_datetime, PaymentStatus, Receipt};

const RECEIPT_COLUMNS: &str = "CAST(id AS SIGNED), order_number, customer_name, \
    CAST(total AS CHAR), payment_method, CAST(paid_at AS DATETIME), CAST(created_at AS DATETIME), \
    CAST(business_id AS SIGNED), CAST(payment_status AS CHAR), CAST(amount_paid AS CHAR), \
    CAST(change_due AS CHAR)";
const RECEIPT_FILTER: &str =
    "(payment_status IN ('paid', 'refunded') OR ((session_id IS NULL OR type = 'online') \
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

fn parse_amount(raw: Option<String>) -> f64 {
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
    let payment_status = row
        .try_get::<Option<String>, _>(8)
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
        total: parse_amount(row.try_get(3).map_err(|error| error.to_string())?),
        payment_method,
        payment_status: PaymentStatus::from_stored(payment_status.as_deref(), paid_at.is_some()),
        amount_paid: parse_amount(row.try_get(9).map_err(|error| error.to_string())?),
        change_due: parse_amount(row.try_get(10).map_err(|error| error.to_string())?),
        paid_at: timestamp,
        paid_at_recorded: paid_at.is_some(),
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

        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).bind(business_id);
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
        let row = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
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

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn stored_receipts_can_be_listed_and_opened() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_203;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = sqlx::query("DELETE FROM pos_orders WHERE business_id = ?").bind(BUSINESS);
    clear.execute(&pool).await?;
    // Every mix of payment state, session, type and status, with repeated and missing times.
    sqlx::query(
        "INSERT INTO pos_orders (owner_id, business_id, order_number, payment_status, session_id, type, status, \
             payment_method, total, paid_at, created_at) \
         SELECT 8203, 8203, CONCAT('R-', ROW_NUMBER() OVER ()), p.v, s.v, t.v, st.v, 'card', 12.5, \
             IF(MOD(n.v, 3) = 0, NULL, TIMESTAMP('2026-01-01') + INTERVAL n.v * 5 HOUR), \
             IF(n.v = 6, NULL, TIMESTAMP('2026-01-02') + INTERVAL n.v * 5 HOUR) \
         FROM (SELECT 'paid' v UNION ALL SELECT 'unpaid' UNION ALL SELECT 'refunded' UNION ALL SELECT NULL) p \
         JOIN (SELECT 5 v UNION ALL SELECT NULL) s JOIN (SELECT 'online' v UNION ALL SELECT 'dine_in') t \
         JOIN (SELECT 'pending' v UNION ALL SELECT 'voided' UNION ALL SELECT 'cancelled' UNION ALL SELECT NULL) st \
         JOIN (SELECT 1 v UNION ALL SELECT 2 UNION ALL SELECT 3 UNION ALL SELECT 4 UNION ALL SELECT 5 \
               UNION ALL SELECT 6 UNION ALL SELECT 7 UNION ALL SELECT 9 UNION ALL SELECT 11) n",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxReceiptRepository::new(pool.clone());
    for (from, to) in [
        ("", ""),
        ("2026-01-02", ""),
        ("", "2026-01-02"),
        ("2026-01-02", "2026-01-03"),
        ("2030-01-01", ""),
    ] {
        let found: Vec<i64> = repository
            .list(BUSINESS, from, to)
            .await
            .unwrap()
            .iter()
            .map(|receipt| receipt.id)
            .collect();
        let expected: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT id FROM pos_orders WHERE business_id = ? AND {RECEIPT_FILTER} \
             AND (? = '' OR COALESCE(paid_at, created_at) >= ?) \
             AND (? = '' OR COALESCE(paid_at, created_at) < DATE_ADD(?, INTERVAL 1 DAY)) \
             ORDER BY COALESCE(paid_at, created_at) DESC, id DESC LIMIT 500"
        )))
        .bind(BUSINESS)
        .bind(from)
        .bind((!from.is_empty()).then_some(from))
        .bind(to)
        .bind((!to.is_empty()).then_some(to))
        .fetch_all(&pool)
        .await?;
        assert_eq!(found, expected, "from {from:?} to {to:?}");
        assert_eq!(found.is_empty(), from.starts_with("2030"));
    }
    let latest = &repository.list(BUSINESS, "", "").await.unwrap()[0];
    let single = repository.get(BUSINESS, latest.id).await.unwrap().unwrap();
    assert_eq!((single.paid_at, single.total), (latest.paid_at, 12.5));
    assert!(repository.get(1, latest.id).await.unwrap().is_none());
    sqlx::query("DELETE FROM pos_orders WHERE business_id = ?")
        .bind(BUSINESS)
        .execute(&pool)
        .await?;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn receipts_carry_the_payment_of_the_order() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_204;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || {
        sqlx::query("DELETE FROM pos_orders WHERE business_id IN (?, ?)")
            .bind(BUSINESS)
            .bind(BUSINESS + 1)
    };
    clear().execute(&pool).await?;
    let paid_at = NaiveDate::from_ymd_opt(2026, 12, 17).and_then(|day| day.and_hms_opt(10, 30, 0));
    let cases = [
        (PaymentStatus::Unpaid, "pending", 0.0, 0.0, None),
        (PaymentStatus::Partial, "pending", 25.0, 5.0, None),
        (PaymentStatus::Paid, "paid", 60.0, 9.5, paid_at),
        (PaymentStatus::Refunded, "refunded", 50.5, 0.0, paid_at),
    ];
    let repository = SqlxReceiptRepository::new(pool.clone());
    for (index, (status, order_status, amount_paid, change_due, paid_at)) in
        cases.into_iter().enumerate()
    {
        // payment_method is left out, as it is for an online menu order.
        let id = sqlx::query(
            "INSERT INTO pos_orders (owner_id, business_id, order_number, type, status, payment_status, \
                 amount_paid, change_due, total, paid_at) \
             VALUES (?, ?, ?, 'online', ?, ?, ?, ?, 50.50, ?)",
        )
        .bind(BUSINESS)
        .bind(BUSINESS)
        .bind(format!("RCPT-{index}"))
        .bind(order_status)
        .bind(status.as_str())
        .bind(amount_paid)
        .bind(change_due)
        .bind(paid_at)
        .execute(&pool)
        .await?
        .last_insert_id() as i64;
        let check = |source: &str, receipt: &Receipt| {
            assert_eq!(
                (
                    receipt.payment_status,
                    receipt.amount_paid,
                    receipt.change_due
                ),
                (status, amount_paid, change_due),
                "{source} of {status:?}"
            );
            assert_eq!(
                receipt.paid_at_recorded,
                paid_at.is_some(),
                "{source} of {status:?}"
            );
            assert!(
                receipt.paid_at.is_some(),
                "{source} of {status:?} has no date"
            );
            assert_eq!(receipt.payment_method, "cash", "{source} of {status:?}");
        };
        check("get", &repository.get(BUSINESS, id).await.unwrap().unwrap());
        // Another business never sees the receipt.
        assert!(repository.get(BUSINESS + 1, id).await.unwrap().is_none());
        for (from, to) in [
            ("", ""),
            ("2020-01-01", ""),
            ("", "2099-12-31"),
            ("2020-01-01", "2099-12-31"),
        ] {
            let list = repository.list(BUSINESS, from, to).await.unwrap();
            let receipt = list.iter().find(|receipt| receipt.id == id);
            check(
                &format!("list from {from:?} to {to:?}"),
                receipt.expect("the order is listed"),
            );
            assert!(repository
                .list(BUSINESS + 1, from, to)
                .await
                .unwrap()
                .is_empty());
        }
    }
    clear().execute(&pool).await?;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_refunded_sale_of_a_cash_session_keeps_its_receipt() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_206;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || {
        sqlx::query("DELETE FROM pos_orders WHERE business_id IN (?, ?)")
            .bind(BUSINESS)
            .bind(BUSINESS + 1)
    };
    clear().execute(&pool).await?;
    let repository = SqlxReceiptRepository::new(pool.clone());
    for (number, status, listed) in [
        ("SESSION-REFUNDED", "refunded", true),
        ("SESSION-UNPAID", "unpaid", false),
    ] {
        let id = sqlx::query(
            "INSERT INTO pos_orders (owner_id, business_id, session_id, order_number, type, status, \
                 payment_status, payment_method, amount_paid, total, paid_at) \
             VALUES (?, ?, 5, ?, 'dine_in', IF(? = 'refunded', 'refunded', 'pending'), ?, 'cash', 50.50, 50.50, \
                 IF(? = 'refunded', TIMESTAMP('2026-12-17 10:30:00'), NULL))",
        )
        .bind(BUSINESS)
        .bind(BUSINESS)
        .bind(number)
        .bind(status)
        .bind(status)
        .bind(status)
        .execute(&pool)
        .await?
        .last_insert_id() as i64;
        let expected = listed.then_some(PaymentStatus::Refunded);
        let list = repository.list(BUSINESS, "", "").await.unwrap();
        let in_list = list.iter().find(|receipt| receipt.id == id);
        assert_eq!(
            in_list.map(|receipt| receipt.payment_status),
            expected,
            "list of {number}"
        );
        let single = repository.get(BUSINESS, id).await.unwrap();
        assert_eq!(
            single.map(|receipt| receipt.payment_status),
            expected,
            "single read of {number}"
        );
        assert!(repository.get(BUSINESS + 1, id).await.unwrap().is_none());
    }
    assert!(repository
        .list(BUSINESS + 1, "", "")
        .await
        .unwrap()
        .is_empty());
    clear().execute(&pool).await?;
    Ok(())
}
