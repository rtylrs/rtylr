//! A day's gross is every sale paid that day and its refunds are every refund
//! made that day, so net sales (gross less refunds) counts a refund once.
use super::SqlxDaySummaryRepository;
use crate::application::DaySummaryRepository;
use sqlx::MySqlPool;
use std::collections::HashMap;

const MONDAY: &str = "2026-03-02";
const TUESDAY: &str = "2026-03-03";

struct Books {
    pool: MySqlPool,
    business: i64,
}

impl Books {
    async fn open() -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let business = sqlx::query_scalar("SELECT CAST(UUID_SHORT() AS SIGNED)")
            .fetch_one(&pool)
            .await?;
        Ok(Self { pool, business })
    }

    /// A sale rung up at drawer 1, in the state its refunds leave it in.
    async fn sale(&self, day: &str, method: &str, total: &str, state: &str) -> sqlx::Result<u64> {
        Ok(sqlx::query(
            "INSERT INTO pos_orders(owner_id,business_id,session_id,order_number,status,payment_status,
             payment_method,total,paid_at) VALUES (?,?,1,UUID(),?,?,?,?,CONCAT(?,' 12:00:00'))",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(state)
        .bind(state)
        .bind(method)
        .bind(total)
        .bind(day)
        .execute(&self.pool)
        .await?
        .last_insert_id())
    }

    async fn refund(&self, order: u64, day: &str, drawer: i64, amount: &str) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO pos_refunds(owner_id,business_id,order_id,session_id,amount,refunded_at)
             VALUES (?,?,?,?,?,CONCAT(?,' 13:00:00'))",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(order)
        .bind(drawer)
        .bind(amount)
        .bind(day)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Gross sales, refunds and orders of a day, and its sales by payment method.
    async fn day(&self, date: &str) -> ((f64, f64, i32), HashMap<String, f64>) {
        let day = SqlxDaySummaryRepository::new(self.pool.clone())
            .get_day_summary(self.business, date)
            .await
            .unwrap();
        (
            (day.total_sales, day.total_refunds, day.total_orders),
            day.payment_breakdown,
        )
    }

    async fn close(self) -> sqlx::Result<()> {
        for statement in [
            "DELETE FROM pos_refunds WHERE business_id=?",
            "DELETE FROM pos_orders WHERE business_id=?",
        ] {
            sqlx::query(statement)
                .bind(self.business)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }
}

fn methods<const N: usize>(rows: [(&str, f64); N]) -> HashMap<String, f64> {
    rows.map(|(method, total)| (method.to_owned(), total))
        .into()
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_full_refund_on_the_day_of_the_sale_nets_to_zero() -> sqlx::Result<()> {
    let books = Books::open().await?;
    let order = books.sale(MONDAY, "cash", "1.00", "refunded").await?;
    books.refund(order, MONDAY, 1, "1.00").await?;

    assert_eq!(
        books.day(MONDAY).await,
        ((1.0, 1.0, 1), methods([("cash", 1.0)]))
    );
    books.close().await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_later_full_refund_leaves_the_day_of_the_sale_as_it_was() -> sqlx::Result<()> {
    let books = Books::open().await?;
    let order = books.sale(MONDAY, "card", "100.00", "paid").await?;
    let before = books.day(MONDAY).await;

    sqlx::query("UPDATE pos_orders SET status='refunded',payment_status='refunded' WHERE business_id=? AND id=?")
        .bind(books.business)
        .bind(order)
        .execute(&books.pool)
        .await?;
    books.refund(order, TUESDAY, 1, "100.00").await?;

    assert_eq!(before, ((100.0, 0.0, 1), methods([("card", 100.0)])));
    assert_eq!(books.day(MONDAY).await, before);
    assert_eq!(books.day(TUESDAY).await, ((0.0, 100.0, 0), methods([])));
    books.close().await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn partial_and_repeated_refunds_from_any_drawer_count_once_each() -> sqlx::Result<()> {
    let books = Books::open().await?;
    // Cash and card, given back in two parts, the second from another drawer.
    let split = books.sale(MONDAY, "split", "100.00", "refunded").await?;
    books.refund(split, MONDAY, 1, "30.00").await?;
    books.refund(split, MONDAY, 2, "70.00").await?;
    let partial = books.sale(MONDAY, "cash", "50.00", "paid").await?;
    books.refund(partial, MONDAY, 1, "10.00").await?;
    books.sale(MONDAY, "cash", "30.00", "paid").await?;
    for state in ["voided", "cancelled", "pending"] {
        let open = books.sale(MONDAY, "cash", "9.00", "paid").await?;
        sqlx::query(
            "UPDATE pos_orders SET status=?,payment_status='unpaid' WHERE business_id=? AND id=?",
        )
        .bind(state)
        .bind(books.business)
        .bind(open)
        .execute(&books.pool)
        .await?;
    }

    assert_eq!(
        books.day(MONDAY).await,
        (
            (180.0, 110.0, 3),
            methods([("split", 100.0), ("cash", 80.0)])
        )
    );
    books.close().await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn refunded_sales_add_up_exactly_in_each_business_on_its_own() -> sqlx::Result<()> {
    // One business sells in pounds, the other in dinars. Order amounts keep two
    // decimals in every currency. Binary floats add these dinars up to 0.6000000000000001.
    let (lira, dinar) = (Books::open().await?, Books::open().await?);
    for total in ["8950000.00", "447500.50"] {
        let order = lira.sale(MONDAY, "cash", total, "refunded").await?;
        lira.refund(order, MONDAY, 1, total).await?;
    }
    for total in ["0.10", "0.20", "0.30"] {
        let order = dinar.sale(MONDAY, "cash", total, "refunded").await?;
        dinar.refund(order, MONDAY, 1, total).await?;
    }

    assert_eq!(
        lira.day(MONDAY).await,
        ((9397500.5, 9397500.5, 2), methods([("cash", 9397500.5)]))
    );
    assert_eq!(
        dinar.day(MONDAY).await,
        ((0.6, 0.6, 3), methods([("cash", 0.6)]))
    );
    lira.close().await?;
    dinar.close().await
}
