//! The cash part of a refund, from the request to the drawer's expected cash.
use super::refund_entry::{drawer, limited, member, refund_app, refunds};
use super::*;
use onion_pos_sessions::{
    application::SessionsService,
    domain::{CloseSessionInput, SessionCash},
    infrastructure::SqlxSessionRepository,
};
use serde_json::{json, Value};

const CASH_LEFT: &str = "The cash part is more than the cash left to refund on this order";
const NO_DRAWER: &str = "Open a register at this location to refund cash";
const REUSED: &str = "This refund key was already used for a different refund";

struct Shop {
    pool: MySqlPool,
    app: Router,
    sessions: SessionsService,
    business: i64,
    location: i64,
    /// The owner's own drawer.
    till: i64,
}

impl Shop {
    async fn open(currency: &str) -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
        let location = i64::try_from(
            sqlx::query(
                "INSERT INTO pos_locations(owner_id,business_id,name,currency) VALUES(?,?,'Till',?)",
            )
            .bind(business)
            .bind(business)
            .bind(currency)
            .execute(&pool)
            .await?
            .last_insert_id(),
        )
        .unwrap();
        let till = drawer(&pool, business, business, location).await?;
        Ok(Self {
            app: refund_app(&pool),
            sessions: SessionsService::new(
                Arc::new(SqlxSessionRepository::new(pool.clone())),
                Arc::new(Tenant),
            ),
            pool,
            business,
            location,
            till,
        })
    }

    fn owner(&self) -> AuthUser {
        member(self.business, "owner")
    }

    /// A paid order rung up at `session`, with the part of it paid in cash.
    async fn sale(
        &self,
        session: Option<i64>,
        method: &str,
        total: &str,
        cash: Option<&str>,
    ) -> sqlx::Result<i64> {
        let id = sqlx::query(
            "INSERT INTO pos_orders(owner_id,business_id,session_id,location_id,order_number,status,
             payment_status,payment_method,total,amount_paid,cash_amount,paid_at)
             VALUES (?,?,?,?,UUID(),'paid','paid',?,?,?,?,NOW())",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(session)
        .bind(self.location)
        .bind(method)
        .bind(total)
        .bind(total)
        .bind(cash)
        .execute(&self.pool)
        .await?
        .last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }

    async fn send(&self, user: AuthUser, order: i64, key: &str, body: Value) -> (u16, Value) {
        send(self.app.clone(), user, order, key.to_owned(), body).await
    }

    async fn refund(&self, order: i64, key: &str, body: Value) -> (u16, Value) {
        self.send(self.owner(), order, key, body).await
    }

    /// Refused, with the text the till shows, and nothing written.
    async fn refused(&self, order: i64, key: &str, body: Value, status: u16, message: &str) {
        let before = refunds(&self.pool, self.business, order).await.unwrap();
        let (code, answer) = self.refund(order, key, body.clone()).await;
        assert_eq!(code, status, "{body}: {answer}");
        assert!(answer.to_string().contains(message), "{body}: {answer}");
        assert_eq!(
            refunds(&self.pool, self.business, order).await.unwrap(),
            before,
            "{body}"
        );
    }

    async fn cash(&self, session: i64) -> SessionCash {
        self.sessions
            .cash(self.business, &self.owner(), session)
            .await
            .unwrap()
    }

    async fn close(&self, session: i64) -> i64 {
        let input = CloseSessionInput {
            id: session,
            owner_id: self.business,
            business_id: self.business,
            staff_id: self.business,
            ..Default::default()
        };
        let closed = self.sessions.close(&self.owner(), input).await.unwrap();
        closed.counts[0].expected.to_cents()
    }

    /// What a closed drawer stored: expected cash, difference and its count.
    async fn stored(&self, session: i64) -> sqlx::Result<(String, String, String, String)> {
        sqlx::query_as(
            "SELECT CAST(s.expected_cash AS CHAR),CAST(s.cash_difference AS CHAR),
                CAST(c.expected AS CHAR),CAST(c.difference AS CHAR)
             FROM pos_sessions s JOIN pos_session_close_counts c
               ON c.business_id=s.business_id AND c.session_id=s.id
             WHERE s.business_id=? AND s.id=? AND s.status='closed'",
        )
        .bind(self.business)
        .bind(session)
        .fetch_one(&self.pool)
        .await
    }

    async fn cash_parts(&self, order: i64) -> sqlx::Result<Vec<Option<String>>> {
        sqlx::query_scalar(
            "SELECT CAST(cash_amount AS CHAR) FROM pos_refunds WHERE business_id=? AND order_id=? ORDER BY id",
        )
        .bind(self.business)
        .bind(order)
        .fetch_all(&self.pool)
        .await
    }

    async fn detail(&self, order: i64) -> Value {
        let response = self
            .app
            .clone()
            .layer(Extension(self.owner()))
            .oneshot(
                Request::get(format!("/pos/orders/v1/orders/{order}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1 << 16).await.unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["order"].clone()
    }

    async fn clear(self) -> sqlx::Result<()> {
        // One delete at a time: a transaction would hold locks other tests wait for.
        for table in [
            "pos_refunds",
            "pos_order_cash_lines",
            "pos_audit_log",
            "pos_outbox",
            "pos_orders",
            "pos_session_close_counts",
            "pos_sessions",
            "pos_locations",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=?"
            )))
            .bind(self.business)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }
}

async fn send(app: Router, user: AuthUser, order: i64, key: String, body: Value) -> (u16, Value) {
    let response = app
        .layer(Extension(user))
        .oneshot(
            Request::post(format!("/pos/orders/refunds/v1/orders/{order}/refund"))
                .header("Idempotency-Key", key)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn body(amount: f64, cash: f64) -> Value {
    json!({"amount": amount, "cash_amount": cash, "reason": "returned"})
}

/// What a till that does not know the cash part sends.
fn unsaid(amount: f64) -> Value {
    json!({"amount": amount, "reason": "returned"})
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_split_refund_takes_only_its_cash_part_out_of_the_drawer() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    // The same $100 order, paid mostly by card and then mostly in cash.
    for (method, cash, cents) in [("card", 40., 4000), ("cash", 60., 6000)] {
        let sale = shop
            .sale(Some(shop.till), method, "100.00", Some(&cash.to_string()))
            .await?;
        let before = shop.cash(shop.till).await;
        let detail = shop.detail(sale).await;
        assert_eq!(
            (
                detail["cash_paid"].as_f64(),
                detail["cash_refunded"].as_f64()
            ),
            (Some(cash), Some(0.)),
            "{method}"
        );

        let (status, answer) = shop.refund(sale, method, body(100., cash)).await;
        assert_eq!(status, 200, "{method}: {answer}");

        let after = shop.cash(shop.till).await;
        assert_eq!(after.cash_refunds - before.cash_refunds, cents, "{method}");
        assert_eq!(
            before.expected_cents() - after.expected_cents(),
            i128::from(cents),
            "{method}"
        );
        let detail = shop.detail(sale).await;
        assert_eq!(
            (detail["status"].as_str(), detail["cash_refunded"].as_f64()),
            (Some("refunded"), Some(cash)),
            "{method}"
        );
    }
    // Both orders went back in full, so nothing is expected in the drawer.
    assert_eq!(shop.close(shop.till).await, 0);
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_refund_without_a_cash_part_counts_as_it_always_did() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let card = shop
        .sale(Some(shop.till), "card", "100.00", Some("40.00"))
        .await?;
    let cash = shop
        .sale(Some(shop.till), "cash", "100.00", Some("60.00"))
        .await?;
    for (order, counted) in [(card, 0), (cash, 7000)] {
        let key = format!("old till {order}");
        let (status, _) = shop.refund(order, &key, unsaid(70.)).await;
        assert_eq!(status, 200);
        assert_eq!(shop.cash(shop.till).await.cash_refunds, counted);
        assert_eq!(shop.cash_parts(order).await?, [None]);
    }

    // The unknown refund used up the cash of the cash order, never less than none.
    shop.refused(cash, "more", body(30., 0.01), 409, CASH_LEFT)
        .await;
    let (status, _) = shop.refund(cash, "rest", body(30., 0.)).await;
    assert_eq!(status, 200);

    // Refunds made after the close leave its stored figures alone.
    assert_eq!(shop.close(shop.till).await, 3000);
    let stored = shop.stored(shop.till).await?;
    let next = drawer(&shop.pool, shop.business, shop.business, shop.location).await?;
    let (status, _) = shop.refund(card, "later", body(30., 30.)).await;
    assert_eq!(status, 200);
    assert_eq!(shop.stored(shop.till).await?, stored);
    assert_eq!(shop.cash(next).await.cash_refunds, 3000);
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_order_says_how_much_of_it_was_refunded_in_any_way() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let split = shop
        .sale(Some(shop.till), "card", "100.00", Some("40.00"))
        .await?;
    let other = shop
        .sale(Some(shop.till), "cash", "100.00", Some("100.00"))
        .await?;
    let refunded = |detail: Value| {
        (
            detail["refunded"].as_f64(),
            detail["cash_refunded"].as_f64(),
        )
    };
    assert_eq!(refunded(shop.detail(split).await), (Some(0.), Some(0.)));

    for (key, refund, all, cash) in [
        ("card only", body(30., 0.), 30., 0.),
        ("some cash", body(20.5, 10.), 50.5, 10.),
        ("unsaid", unsaid(9.5), 60., 10.),
    ] {
        let (status, answer) = shop.refund(split, key, refund).await;
        assert_eq!(status, 200, "{key}: {answer}");
        assert_eq!(
            refunded(shop.detail(split).await),
            (Some(all), Some(cash)),
            "{key}"
        );
    }
    // The refunds of one order never show on another.
    assert_eq!(refunded(shop.detail(other).await), (Some(0.), Some(0.)));

    // Nor do those of another business, even filed under this order's number.
    let neighbour = Shop::open("USD").await?;
    sqlx::query(
        "INSERT INTO pos_refunds(owner_id,business_id,order_id,amount,cash_amount,reason)
         VALUES (?,?,?,70,70,'theirs')",
    )
    .bind(neighbour.business)
    .bind(neighbour.business)
    .bind(split)
    .execute(&neighbour.pool)
    .await?;
    assert_eq!(refunded(shop.detail(split).await), (Some(60.), Some(10.)));
    neighbour.clear().await?;

    // Paid 12 for an order of 10: the tip can go back too, and is counted.
    let tipped = shop
        .sale(Some(shop.till), "cash", "10.00", Some("10.00"))
        .await?;
    sqlx::query("UPDATE pos_orders SET amount_paid=12 WHERE business_id=? AND id=?")
        .bind(shop.business)
        .bind(tipped)
        .execute(&shop.pool)
        .await?;
    let (status, answer) = shop.refund(tipped, "with tip", body(12., 10.)).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(refunded(shop.detail(tipped).await), (Some(12.), Some(10.)));
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn two_refunds_at_once_never_give_back_more_than_was_paid() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let sale = shop
        .sale(Some(shop.till), "cash", "100.00", Some("60.00"))
        .await?;
    // The cash covers the one in cash, so only the total can refuse either.
    let (card, cash) = tokio::join!(
        shop.refund(sale, "by card", body(60., 0.)),
        shop.refund(sale, "in cash", body(60., 60.)),
    );
    let mut statuses = [card.0, cash.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 400], "{card:?} {cash:?}");
    let (lost, paid) = if card.0 == 400 {
        (card.1, 6000)
    } else {
        (cash.1, 0)
    };
    assert!(
        lost.to_string().contains("Refund exceeds order total"),
        "{lost}"
    );
    assert_eq!(shop.cash(shop.till).await.cash_refunds, paid);
    assert_eq!(shop.detail(sale).await["refunded"].as_f64(), Some(60.));
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_cash_part_never_exceeds_the_refund_or_the_cash_taken() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let split = shop
        .sale(Some(shop.till), "card", "100.00", Some("40.00"))
        .await?;
    let card = shop.sale(Some(shop.till), "card", "20.00", None).await?;
    for (order, amount, cash, status, message) in [
        (split, 50., -1., 400, "cash_amount must be greater than"),
        (split, 30., 30.01, 400, "Cash part is more than the refund"),
        (split, 50., 40.01, 409, CASH_LEFT),
        (card, 20., 0.01, 409, CASH_LEFT),
    ] {
        shop.refused(order, "no", body(amount, cash), status, message)
            .await;
    }

    // Two parts share the cash the order took.
    let (status, _) = shop.refund(split, "one", body(25., 25.)).await;
    assert_eq!(status, 200);
    shop.refused(split, "two", body(20., 15.01), 409, CASH_LEFT)
        .await;
    let (status, _) = shop.refund(split, "two", body(20., 15.)).await;
    assert_eq!(status, 200);
    assert_eq!(
        shop.cash_parts(split).await?,
        [Some("25.00".to_owned()), Some("15.00".to_owned())]
    );
    shop.refused(split, "three", body(55., 0.01), 409, CASH_LEFT)
        .await;
    assert_eq!(shop.cash(shop.till).await.cash_refunds, 4000);
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_retry_with_another_cash_part_is_refused_and_two_cannot_share_the_last_cash(
) -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let sale = shop
        .sale(Some(shop.till), "card", "100.00", Some("40.00"))
        .await?;
    let (status, first) = shop.refund(sale, "key", body(30., 10.)).await;
    assert_eq!(status, 200);
    let (status, again) = shop.refund(sale, "key", body(30., 10.)).await;
    assert_eq!((status, &again["refund_id"]), (200, &first["refund_id"]));
    for other in [body(30., 11.), body(30., 0.), unsaid(30.)] {
        shop.refused(sale, "key", other, 409, REUSED).await;
    }
    let (status, _) = shop.refund(sale, "unsaid", unsaid(5.)).await;
    assert_eq!(status, 200);
    shop.refused(sale, "unsaid", body(5., 0.), 409, REUSED)
        .await;

    // $30 of cash is left: only one of two refunds of all of it goes through.
    let (a, b) = tokio::join!(
        shop.refund(sale, "a", body(30., 30.)),
        shop.refund(sale, "b", body(30., 30.)),
    );
    let mut statuses = [a.0, b.0];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409], "{a:?} {b:?}");
    let lost = if a.0 == 409 { a.1 } else { b.1 };
    assert!(lost.to_string().contains(CASH_LEFT), "{lost}");
    assert_eq!(shop.cash(shop.till).await.cash_refunds, 4000);
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn cash_leaves_the_drawer_that_paid_it_and_none_needs_no_drawer() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let other = Shop::open("KWD").await?;
    // Rung up at a colleague's drawer, given back from the owner's.
    let colleague = drawer(&shop.pool, shop.business, shop.business + 9, shop.location).await?;
    let sale = shop
        .sale(Some(colleague), "card", "100.00", Some("40.00"))
        .await?;
    let theirs = other
        .sale(Some(other.till), "card", "10.00", Some("4.00"))
        .await?;

    // Neither another business nor a role without the right gets anywhere.
    let place = shop.location.to_string();
    let at: &[&str] = &[&place];
    let without = limited(shop.business, &[("pos:orders:create", at)]);
    for (user, order, expected) in [
        (other.owner(), sale, 404),
        (shop.owner(), theirs, 404),
        (without, sale, 403),
    ] {
        let (status, _) = shop.send(user, order, "no", body(10., 1.)).await;
        assert_eq!(status, expected);
    }
    let with = limited(shop.business, &[("pos:orders:refund", at)]);
    for (who, user) in [
        ("owner", shop.owner()),
        ("admin", member(shop.business, "admin")),
        ("with the right", with),
    ] {
        let (status, answer) = shop.send(user, sale, who, body(10., 5.)).await;
        assert_eq!(status, 200, "{who}: {answer}");
    }
    assert_eq!(shop.cash(shop.till).await.cash_refunds, 1500);
    let sold: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pos_refunds WHERE business_id=? AND session_id=?")
            .bind(shop.business)
            .bind(colleague)
            .fetch_one(&shop.pool)
            .await?;
    assert_eq!(sold, 0);

    // History names the cash part and files the line under the drawer that paid.
    let lines: Vec<(Option<i64>, String)> = sqlx::query_as(
        "SELECT session_id,CAST(after_state AS CHAR) FROM pos_audit_log
         WHERE business_id=? AND entity_id=? AND action='order.refunded' ORDER BY id",
    )
    .bind(shop.business)
    .bind(sale)
    .fetch_all(&shop.pool)
    .await?;
    assert_eq!(lines.len(), 3);
    for (session, state) in lines {
        let state: Value = serde_json::from_str(&state).unwrap();
        assert_eq!(session, Some(shop.till));
        assert_eq!(
            (&state["cash_amount"], &state["session_id"]),
            (&json!(5.0), &json!(shop.till))
        );
    }

    // With no register open, only a refund that pays no cash goes through.
    shop.close(shop.till).await;
    let loose = shop.sale(None, "cash", "20.00", Some("20.00")).await?;
    shop.refused(loose, "cash", body(20., 0.01), 409, NO_DRAWER)
        .await;
    shop.refused(loose, "unsaid", unsaid(20.), 409, NO_DRAWER)
        .await;
    let (status, answer) = shop.refund(loose, "other", body(20., 0.)).await;
    assert_eq!(status, 200, "{answer}");

    // The other business kept its own order and drawer, in its own currency.
    assert_eq!(refunds(&other.pool, other.business, theirs).await?.0, 0);
    let (status, _) = other.refund(theirs, "own", body(1.25, 1.25)).await;
    assert_eq!(status, 200);
    let cash = other.cash(other.till).await;
    assert_eq!((cash.currency.as_str(), cash.cash_refunds), ("KWD", 125));
    other.clear().await?;
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires migrated MySQL and performance_schema lock visibility"]
async fn a_close_and_a_cash_refund_never_miss_each_other() -> sqlx::Result<()> {
    let shop = Shop::open("USD").await?;
    let sale = shop
        .sale(Some(shop.till), "card", "100.00", Some("40.00"))
        .await?;
    // The refund came first: the close counts it.
    let (status, _) = shop.refund(sale, "first", body(20., 15.)).await;
    assert_eq!(status, 200);

    // The close came first: the refund waits for it, then finds no drawer.
    let mut close = shop.pool.begin().await?;
    let blocker: i64 = sqlx::query_scalar(
        "SELECT CAST(CONNECTION_ID() AS SIGNED) FROM pos_sessions WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(shop.business)
    .bind(shop.till)
    .fetch_one(&mut *close)
    .await?;
    let late = tokio::spawn(send(
        shop.app.clone(),
        shop.owner(),
        sale,
        "late".into(),
        body(20., 5.),
    ));
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM performance_schema.data_lock_waits w
                 JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID
                 WHERE t.PROCESSLIST_ID=?",
            )
            .bind(blocker)
            .fetch_one(&shop.pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the refund must wait for the close");
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(shop.till)
    .execute(&mut *close)
    .await?;
    close.commit().await?;
    let (status, answer) = late.await.unwrap();
    assert_eq!(status, 409);
    assert!(answer.to_string().contains(NO_DRAWER), "{answer}");
    assert_eq!(
        shop.cash_parts(sale).await?,
        [Some("15.00".to_owned())],
        "the late refund wrote nothing"
    );

    sqlx::query(
        "UPDATE pos_sessions SET status='open',closed_at=NULL WHERE business_id=? AND id=?",
    )
    .bind(shop.business)
    .bind(shop.till)
    .execute(&shop.pool)
    .await?;
    assert_eq!(shop.close(shop.till).await, 2500);
    shop.clear().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn lira_cash_parts_are_exact_and_foreign_cash_counts_as_before() -> sqlx::Result<()> {
    let lira = Shop::open("LBP").await?;
    let sale = lira
        .sale(Some(lira.till), "card", "120000000.50", Some("45000000.50"))
        .await?;
    let (status, _) = lira
        .refund(sale, "lira", body(120_000_000.5, 45_000_000.5))
        .await;
    assert_eq!(status, 200);
    let cash = lira.cash(lira.till).await;
    assert_eq!(
        (cash.cash_sales, cash.cash_refunds, cash.expected_cents()),
        (4_500_000_050, 4_500_000_050, 0)
    );

    // A dollar order paid with pounds: the refund is in dollars, whether or not
    // the till says it was cash, and the pounds stay as they were.
    let dollar = Shop::open("USD").await?;
    let mut seen = Vec::new();
    for (key, refund) in [("unsaid", unsaid(20.)), ("said", body(20., 20.))] {
        let sale = dollar
            .sale(Some(dollar.till), "cash", "20.00", Some("20.00"))
            .await?;
        sqlx::query(
            "INSERT INTO pos_order_cash_lines(business_id,order_id,session_id,direction,currency,amount,
                exchange_rate,base_amount,order_currency,order_exchange_rate)
             VALUES (?,?,?,'tendered','LBP',1790000,89500,20,'USD',1)",
        )
        .bind(dollar.business)
        .bind(sale)
        .bind(dollar.till)
        .execute(&dollar.pool)
        .await?;
        let before = dollar.cash(dollar.till).await;
        let (status, _) = dollar.refund(sale, key, refund).await;
        assert_eq!(status, 200);
        let after = dollar.cash(dollar.till).await;
        assert_eq!(after.other_currencies, before.other_currencies);
        seen.push(after.cash_refunds - before.cash_refunds);
    }
    assert_eq!(seen, [2000, 2000]);
    dollar.clear().await?;
    lira.clear().await
}
