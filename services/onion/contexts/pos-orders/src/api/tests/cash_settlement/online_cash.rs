use super::gift::{card, cash, gift, pay as pay_with_gift, waiting_on};
use super::refund_entry::{drawer, refund, refund_app};
use super::*;
use crate::domain::{PricedLine, PublicSale};
use onion_pos_sessions::{
    application::{CloseLock, SessionRepository},
    domain::CloseSessionInput,
    infrastructure::SqlxSessionRepository,
};
use serde_json::json;
use voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest;

struct Shop {
    pool: MySqlPool,
    business: i64,
    location: i64,
    app: Router,
}

impl Shop {
    async fn open() -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
        sqlx::query("INSERT INTO businesses(id,owner_id,name,currency) VALUES(?,?,UUID(),'USD')")
            .bind(business)
            .bind(business)
            .execute(&pool)
            .await?;
        let mut shop = Self {
            app: refund_app(&pool),
            pool,
            business,
            location: 0,
        };
        shop.location = shop.branch().await?;
        Ok(shop)
    }

    async fn branch(&self) -> sqlx::Result<i64> {
        let id = sqlx::query(
            "INSERT INTO pos_locations(owner_id,business_id,name,currency) VALUES(?,?,'Main','USD')",
        )
        .bind(self.business)
        .bind(self.business)
        .execute(&self.pool)
        .await?
        .last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }

    fn person(&self, id: i64) -> AuthUser {
        AuthUser {
            user_id: id,
            ..cashier(self.business, "owner")
        }
    }

    /// An open drawer with 50 in it.
    async fn till(&self, staff: i64, location: i64) -> sqlx::Result<i64> {
        let id = drawer(&self.pool, self.business, staff, location).await?;
        sqlx::query("UPDATE pos_sessions SET opening_cash=50 WHERE business_id=? AND id=?")
            .bind(self.business)
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(id)
    }

    /// A guest's order with 6 on each line, written as the public menu writes it.
    async fn order(&self, mode: &str, location: Option<i64>, lines: usize) -> i64 {
        let request = CreatePublicOrderRequest {
            owner_id: self.business,
            location_id: location,
            fulfillment_mode: Some(mode.into()),
            ..Default::default()
        };
        let line = || PricedLine {
            menu_item_id: 1,
            name: "Tea".into(),
            quantity: 1.,
            price: 6.,
            tax_rate: 0.,
            notes: String::new(),
        };
        let sale = PublicSale {
            request: &request,
            lines: std::iter::repeat_with(line).take(lines).collect(),
        };
        let saved = SqlOrders(self.pool.clone()).insert_public(&sale).await;
        saved.ok().unwrap().0
    }

    async fn guest(&self, mode: &str) -> i64 {
        self.order(mode, Some(self.location), 1).await
    }

    /// The drawer an order's cash is counted in.
    async fn drawer_of(&self, order: i64) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar("SELECT session_id FROM pos_orders WHERE business_id=? AND id=?")
            .bind(self.business)
            .bind(order)
            .fetch_one(&self.pool)
            .await
    }

    /// The sales, cash sales and orders a drawer shows.
    async fn totals(&self, till: i64) -> sqlx::Result<(String, String, i64)> {
        sqlx::query_as(
            "SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),CAST(total_orders AS SIGNED)
             FROM pos_sessions WHERE business_id=? AND id=?",
        )
        .bind(self.business)
        .bind(till)
        .fetch_one(&self.pool)
        .await
    }

    async fn accept_lira(&self) -> sqlx::Result<()> {
        sqlx::query(
            "INSERT INTO business_currencies(business_id,code,minor_units) VALUES(?,'LBP',2)",
        )
        .bind(self.business)
        .execute(&self.pool)
        .await?;
        sqlx::query(
            "INSERT INTO business_exchange_rates(business_id,code,manual_rate) VALUES(?,'LBP',90000)",
        )
        .bind(self.business)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn pay(&self, by: i64, order: i64, body: &'static str) -> StatusCode {
        let path = format!("/pos/orders/payments/v1/orders/{order}/payment");
        post(self.app.clone(), self.person(by), path, body).await
    }

    /// The expected cash in cents, and what is expected in other currencies.
    async fn expected(&self, till: i64) -> (i128, Vec<(String, String)>) {
        let sessions = SqlxSessionRepository::new(self.pool.clone());
        let session = sessions.get(self.business, till).await.unwrap();
        let cash = sessions.session_cash(&session).await.unwrap();
        (
            cash.expected_cents(),
            cash.other_currencies
                .iter()
                .map(|other| (other.currency.clone(), other.expected().format(2)))
                .collect(),
        )
    }

    async fn close(self) -> sqlx::Result<()> {
        use sqlx::Connection;
        let orders: Vec<i64> = sqlx::query_scalar("SELECT id FROM pos_orders WHERE business_id=?")
            .bind(self.business)
            .fetch_all(&self.pool)
            .await?;
        // A payment starts a delivery in the background: end it before its rows go.
        for order in orders {
            let repository = SqlOrders(self.pool.clone());
            repository.deliver(self.business, order).await.unwrap();
        }
        let mut conn = self.pool.acquire().await?;
        // Avoid locking gaps in the rows of another test.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
            .execute(&mut *conn)
            .await?;
        let mut tx = conn.begin().await?;
        for lines in ["pos_order_payments", "pos_order_items"] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE l FROM {lines} l JOIN pos_orders o ON o.id=l.order_id WHERE o.business_id=?"
            )))
            .bind(self.business)
            .execute(&mut *tx)
            .await?;
        }
        for table in [
            "pos_gift_card_transactions",
            "pos_gift_cards",
            "finance_outbox",
            "finance_invoices",
            "finance_invoice_sequences",
            "stock_pos_sales",
            "crm_customers",
            "pos_session_close_counts",
            "pos_order_cash_lines",
            "pos_refunds",
            "platform_events",
            "pos_outbox",
            "pos_audit_log",
            "pos_order_sequences",
            "pos_orders",
            "pos_sessions",
            "pos_locations",
            "business_exchange_rates",
            "business_currencies",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=?"
            )))
            .bind(self.business)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("DELETE FROM businesses WHERE id=?")
            .bind(self.business)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }
}

const CASH: &str = r#"{"payment_method":"cash","amount_paid":10}"#;
const CARD: &str = r#"{"payment_method":"card","amount_paid":6}"#;
const SPLIT: &str = r#"{"payment_method":"split","amount_paid":6,"cash_amount":2}"#;
const LIRA: &str = r#"{"payment_method":"cash","amount_paid":6,"order_exchange_rate":"1",
    "cash_tendered":[{"currency":"LBP","amount":540000,"exchange_rate":"90000"}]}"#;

// The till's rate is half of the server's, so the line is flagged.
const OLD_RATE: &str = r#"{"payment_method":"cash","amount_paid":6,"order_exchange_rate":"1",
    "cash_tendered":[{"currency":"LBP","amount":270000,"exchange_rate":"45000"}]}"#;

fn dollars(amount: i128) -> (i128, Vec<(String, String)>) {
    (amount * 100, vec![])
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn cash_for_an_online_order_is_in_the_drawer_of_who_took_it() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let (ana, ben) = (shop.business, shop.business + 1);
    let mine = shop.till(ana, shop.location).await?;
    let other = shop.till(ben, shop.location).await?;
    let mut expected = 50;
    for mode in ["delivery", "pickup", "dine_in", ""] {
        let order = shop.guest(mode).await;
        assert_eq!(shop.pay(ana, order, CASH).await, StatusCode::OK);
        expected += 6;
        assert_eq!(shop.expected(mine).await, dollars(expected), "{mode}");
        // A second till cannot take the same order again.
        assert_eq!(shop.pay(ben, order, CASH).await, StatusCode::CONFLICT);
    }
    assert_eq!(
        shop.pay(ana, shop.guest("pickup").await, CARD).await,
        StatusCode::OK
    );
    assert_eq!(shop.expected(mine).await, dollars(expected));
    assert_eq!(
        shop.pay(ana, shop.guest("pickup").await, SPLIT).await,
        StatusCode::OK
    );
    assert_eq!(shop.expected(mine).await, dollars(expected + 2));
    assert_eq!(shop.expected(other).await, dollars(50));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn online_cash_in_a_second_currency_is_in_the_drawer_too() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    shop.accept_lira().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(shop.business, order, LIRA).await, StatusCode::OK);
    assert_eq!(
        shop.expected(till).await,
        (5000, vec![("LBP".into(), "540000.00".into())])
    );
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn refunded_online_cash_leaves_the_drawer_that_hands_it_back() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let (ana, ben) = (shop.business, shop.business + 1);
    let mine = shop.till(ana, shop.location).await?;
    let other = shop.till(ben, shop.location).await?;
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(ana, order, CASH).await, StatusCode::OK);
    assert_eq!(
        refund(&shop.app, shop.person(ana), order, Some("first"), 6.)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(shop.expected(mine).await, dollars(50));
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(ana, order, CASH).await, StatusCode::OK);
    assert_eq!(
        refund(&shop.app, shop.person(ben), order, Some("second"), 6.)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(shop.expected(mine).await, dollars(56));
    assert_eq!(shop.expected(other).await, dollars(44));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn online_cash_without_a_drawer_here_is_still_taken_and_counted_nowhere() -> sqlx::Result<()>
{
    let shop = Shop::open().await?;
    let (ana, ben) = (shop.business, shop.business + 1);
    let elsewhere = shop.till(ana, shop.branch().await?).await?;
    let closed = shop.till(ben, shop.location).await?;
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(closed)
    .execute(&shop.pool)
    .await?;
    for by in [ana, ben, ben + 1] {
        let order = shop.guest("delivery").await;
        assert_eq!(shop.pay(by, order, CASH).await, StatusCode::OK);
        assert_eq!(shop.drawer_of(order).await?, None);
    }
    assert_eq!(shop.expected(elsewhere).await, dollars(50));
    assert_eq!(shop.expected(closed).await, dollars(50));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_rest_of_an_order_begun_with_a_gift_card_takes_no_drawer() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let order = shop.guest("delivery").await;
    card(&shop.pool, shop.business, 20).await?;
    sqlx::query(
        "INSERT INTO pos_gift_card_transactions(gift_card_id,owner_id,business_id,type,order_ref,amount,balance_after,created_by)
         SELECT id,owner_id,business_id,'redeem',?,4,16,1 FROM pos_gift_cards WHERE business_id=?",
    )
    .bind(format!("order:{order}"))
    .bind(shop.business)
    .execute(&shop.pool)
    .await?;
    assert_eq!(shop.pay(shop.business, order, SPLIT).await, StatusCode::OK);
    assert_eq!(shop.drawer_of(order).await?, None);
    assert_eq!(shop.expected(till).await, dollars(50));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_gift_card_with_cash_on_an_online_order_stays_without_a_drawer() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let order = shop.guest("delivery").await;
    let code = card(&shop.pool, shop.business, 20).await?;
    // The second one is the till asking again after a lost answer.
    for _ in 0..2 {
        let lines = json!([gift(&code, 400), cash(200)]);
        let owner = shop.person(shop.business);
        assert_eq!(
            pay_with_gift(shop.app.clone(), owner, order, "online", lines).await,
            StatusCode::OK
        );
        assert_eq!(shop.drawer_of(order).await?, None);
    }
    assert_eq!(shop.expected(till).await, dollars(50));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_drawer_shows_its_online_sales_with_their_lines_and_flags() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    shop.accept_lira().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let order = shop.guest("delivery").await;
    assert_eq!(
        shop.pay(shop.business, order, OLD_RATE).await,
        StatusCode::OK
    );
    assert_eq!(shop.totals(till).await?, ("6.00".into(), "6.00".into(), 1));
    for statement in [
        "SELECT session_id FROM pos_order_cash_lines WHERE business_id=? AND order_id=?",
        "SELECT session_id FROM pos_audit_log WHERE business_id=? AND entity_id=?
         AND entity_type='order' AND action='sale.cash.rate_flagged'",
    ] {
        let drawers: Vec<Option<i64>> = sqlx::query_scalar(statement)
            .bind(shop.business)
            .bind(order)
            .fetch_all(&shop.pool)
            .await?;
        assert_eq!(drawers, [Some(till)]);
    }
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables and performance_schema"]
async fn online_cash_and_a_closing_drawer_wait_for_each_other() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let who = shop.business;
    for close_first in [true, false] {
        let till = shop.till(who, shop.location).await?;
        let order = shop.guest("delivery").await;
        let mut blocker = shop.pool.begin().await?;
        let blocking: i64 = sqlx::query_scalar("SELECT CAST(CONNECTION_ID() AS SIGNED)")
            .fetch_one(&mut *blocker)
            .await?;
        if close_first {
            sqlx::query("UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?")
                .bind(who)
                .bind(till)
                .execute(&mut *blocker)
                .await?;
        } else {
            // The payment stops here, after it has its drawer.
            sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
                VALUES (?,'pos_order_paid','pos_order',?,'{}',?,NOW())")
                .bind(who)
                .bind(order)
                .bind(format!("pos_order_paid:pos_order:{order}"))
                .execute(&mut *blocker)
                .await?;
            // MySQL files the lock of a row that was only inserted under whoever waits
            // for it, so waiting_on would not find this connection.
            sqlx::query(
                "SELECT id FROM pos_outbox WHERE business_id=? AND dedupe_key=? FOR UPDATE",
            )
            .bind(who)
            .bind(format!("pos_order_paid:pos_order:{order}"))
            .execute(&mut *blocker)
            .await?;
        }
        let path = format!("/pos/orders/payments/v1/orders/{order}/payment");
        let payment = tokio::spawn(post(shop.app.clone(), shop.person(who), path, CASH));
        if close_first {
            waiting_on(&shop.pool, "pos_sessions", blocking).await?;
            blocker.commit().await?;
            assert_eq!(payment.await.unwrap(), StatusCode::BAD_REQUEST);
            assert_eq!(shop.drawer_of(order).await?, None);
            assert_eq!(shop.expected(till).await, dollars(50));
            continue;
        }
        waiting_on(&shop.pool, "pos_outbox", blocking).await?;
        let sessions = SqlxSessionRepository::new(shop.pool.clone());
        let location = Some(shop.location);
        let close = tokio::spawn(async move {
            let input = CloseSessionInput {
                id: till,
                owner_id: who,
                business_id: who,
                staff_id: who,
                closing_float: 56.,
                counts: vec![],
                terminal_id: None,
            };
            sessions.close(&input, location, CloseLock::ById).await
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!close.is_finished(), "the close must wait for the payment");
        blocker.rollback().await?;
        assert_eq!(payment.await.unwrap(), StatusCode::OK);
        assert!(close.await.unwrap().is_ok());
        let counted: (String, String) = sqlx::query_as(
            "SELECT CAST(expected_cash AS CHAR),CAST(cash_difference AS CHAR) FROM pos_sessions WHERE business_id=? AND id=?",
        )
        .bind(who)
        .bind(till)
        .fetch_one(&shop.pool)
        .await?;
        assert_eq!(counted, ("56.00".into(), "0.00".into()));
    }
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_drawer_of_another_business_never_takes_the_cash() -> sqlx::Result<()> {
    let (shop, other) = (Shop::open().await?, Shop::open().await?);
    let who = shop.business;
    // The same account has a drawer open there, at a location with the same id.
    let foreign = other.till(who, shop.location).await?;
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(who, order, CASH).await, StatusCode::OK);
    assert_eq!(shop.drawer_of(order).await?, None);
    let till = shop.till(who, shop.location).await?;
    let newest = other.till(who, shop.location).await?;
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(who, order, CASH).await, StatusCode::OK);
    assert_eq!(shop.drawer_of(order).await?, Some(till));
    for drawer in [foreign, newest] {
        assert_eq!(
            other.totals(drawer).await?,
            ("0.00".into(), "0.00".into(), 0)
        );
    }
    // Nor can that business pay this one's order.
    let order = shop.guest("delivery").await;
    assert_eq!(other.pay(who, order, CASH).await, StatusCode::NOT_FOUND);
    other.close().await?;
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn other_orders_without_a_drawer_stay_without_one() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let customer = sqlx::query(
        "INSERT INTO crm_customers(owner_id,business_id,first_name) VALUES (?,?,'Test')",
    )
    .bind(shop.business)
    .bind(shop.business)
    .execute(&shop.pool)
    .await?
    .last_insert_id();
    for (staff, body) in [
        (None, CARD),
        (None, r#"{"payment_method":"on_account","amount_paid":6}"#),
        (Some(shop.business + 5), CASH),
    ] {
        let order = shop.guest("delivery").await;
        sqlx::query("UPDATE pos_orders SET staff_id=?,customer_id=? WHERE business_id=? AND id=?")
            .bind(staff)
            .bind(customer)
            .bind(shop.business)
            .bind(order)
            .execute(&shop.pool)
            .await?;
        assert_eq!(shop.pay(shop.business, order, body).await, StatusCode::OK);
        assert_eq!(shop.drawer_of(order).await?, None, "{body}");
    }
    assert_eq!(shop.expected(till).await, dollars(50));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn both_bills_of_a_split_online_order_are_in_the_drawer() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let till = shop.till(shop.business, shop.location).await?;
    let order = shop.order("dine_in", Some(shop.location), 2).await;
    let lines: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM pos_order_items WHERE order_id=? ORDER BY id")
            .bind(order)
            .fetch_all(&shop.pool)
            .await?;
    let groups: Vec<_> = lines
        .iter()
        .map(|line| json!({"item_ids":[line.to_string()]}))
        .collect();
    let response = shop
        .app
        .clone()
        .layer(Extension(shop.person(shop.business)))
        .oneshot(
            Request::post(format!("/pos/orders/splits/v1/orders/{order}/split"))
                .body(Body::from(json!({"splits":groups}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bills: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM pos_orders WHERE business_id=? AND id<>? ORDER BY id")
            .bind(shop.business)
            .bind(order)
            .fetch_all(&shop.pool)
            .await?;
    assert_eq!(bills.len(), 2);
    for bill in bills {
        assert_eq!(shop.pay(shop.business, bill, CASH).await, StatusCode::OK);
    }
    assert_eq!(shop.expected(till).await, dollars(62));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn someone_without_a_drawer_refunds_from_the_one_that_took_the_cash() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let (ana, ben) = (shop.business, shop.business + 1);
    let till = shop.till(ana, shop.location).await?;
    let (first, second) = (shop.guest("pickup").await, shop.guest("pickup").await);
    for order in [first, second] {
        assert_eq!(shop.pay(ana, order, CASH).await, StatusCode::OK);
    }
    let back = |order, key| refund(&shop.app, shop.person(ben), order, Some(key), 6.);
    assert_eq!(back(first, "first").await.0, StatusCode::OK);
    assert_eq!(shop.expected(till).await, dollars(56));
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(till)
    .execute(&shop.pool)
    .await?;
    assert_eq!(back(second, "second").await.0, StatusCode::CONFLICT);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_order_without_a_location_needs_a_drawer_without_one() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let who = shop.business;
    shop.till(who, shop.location).await?;
    let order = shop.order("pickup", None, 1).await;
    assert_eq!(shop.pay(who, order, CASH).await, StatusCode::OK);
    assert_eq!(shop.drawer_of(order).await?, None);
    let till = open_session(&shop.pool, who).await?;
    let order = shop.order("pickup", None, 1).await;
    assert_eq!(shop.pay(who, order, CASH).await, StatusCode::OK);
    assert_eq!(shop.drawer_of(order).await?, Some(till));
    assert_eq!(shop.totals(till).await?, ("6.00".into(), "6.00".into(), 1));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_cash_part_of_an_online_order_goes_back_from_the_drawer_that_took_it(
) -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    let (ana, ben) = (shop.business, shop.business + 1);
    let till = shop.till(ana, shop.location).await?;
    let back = |by, order: i64, key: &'static str| {
        let app = shop.app.clone().layer(Extension(shop.person(by)));
        async move {
            app.oneshot(
                Request::post(format!("/pos/orders/refunds/v1/orders/{order}/refund"))
                    .header("Idempotency-Key", key)
                    .body(Body::from(
                        json!({"amount":6,"cash_amount":2,"reason":"returned"}).to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
        }
    };
    // Ben has no drawer of his own.
    for (by, key) in [(ana, "own"), (ben, "other")] {
        let order = shop.guest("delivery").await;
        assert_eq!(shop.pay(ana, order, SPLIT).await, StatusCode::OK);
        assert_eq!(shop.expected(till).await, dollars(52));
        assert_eq!(back(by, order, key).await, StatusCode::OK);
        assert_eq!(shop.expected(till).await, dollars(50));
    }
    let order = shop.guest("delivery").await;
    assert_eq!(shop.pay(ana, order, SPLIT).await, StatusCode::OK);
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(till)
    .execute(&shop.pool)
    .await?;
    assert_eq!(back(ben, order, "late").await, StatusCode::CONFLICT);
    shop.close().await
}
