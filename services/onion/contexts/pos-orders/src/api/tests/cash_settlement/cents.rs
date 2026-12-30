use super::refund_entry::{drawer, member, refund_app};
use super::*;
use serde_json::{json, Value};

/// A branch with an open drawer that sells one product per price.
pub(super) struct Branch {
    pub(super) pool: MySqlPool,
    app: Router,
    pub(super) business: i64,
    pub(super) location: i64,
    pub(super) till: i64,
}
impl Branch {
    pub(super) async fn open(currency: &str) -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
        sqlx::query("INSERT INTO businesses(id,owner_id,name,currency) VALUES(?,?,?,?)")
            .bind(business)
            .bind(business)
            // Business names are unique.
            .bind(format!("Cents {business}"))
            .bind(currency)
            .execute(&pool)
            .await?;
        let location = sqlx::query(
            "INSERT INTO pos_locations(owner_id,business_id,name,currency) VALUES(?,?,'Till',?)",
        )
        .bind(business)
        .bind(business)
        .bind(currency)
        .execute(&pool)
        .await?
        .last_insert_id();
        let location = i64::try_from(location).unwrap();
        Ok(Self {
            app: refund_app(&pool),
            till: drawer(&pool, business, business, location).await?,
            pool,
            business,
            location,
        })
    }
    pub(super) async fn send(&self, path: String, key: &str, body: Value) -> (StatusCode, Value) {
        self.send_as(self.business, path, key, body).await
    }
    pub(super) async fn send_as(
        &self,
        business: i64,
        path: String,
        key: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let response = self
            .app
            .clone()
            .layer(Extension(member(business, "owner")))
            .oneshot(
                Request::post(path)
                    .header("Idempotency-Key", key)
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    /// A new order at this price and tax, made the way the till makes it.
    async fn sell(&self, price: &str, tax: i64, quantity: f64) -> sqlx::Result<i64> {
        let product = self.product(price, tax).await?;
        let (status, made) = self
            .send(
                "/pos/orders/v1/orders".into(),
                &uuid::Uuid::new_v4().to_string(),
                json!({
                    "session_id": self.till.to_string(), "location_id": self.location.to_string(),
                    "type": "takeaway",
                    "items": [{"menu_item_id": product.to_string(), "quantity": quantity}]
                }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{made}");
        Ok(made["order_id"].as_str().unwrap().parse().unwrap())
    }
    pub(super) async fn product(&self, price: &str, tax: i64) -> sqlx::Result<u64> {
        Ok(sqlx::query(
            "INSERT INTO erp_products(owner_id,business_id,name,sale_price,tax_rate,is_active,is_supply)
             VALUES(?,?,'Tea',?,?,TRUE,FALSE)",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(price)
        .bind(tax)
        .execute(&self.pool)
        .await?
        .last_insert_id())
    }
    pub(super) async fn pay(&self, order: i64, key: &str, body: &Value) -> (StatusCode, Value) {
        let path = format!("/pos/orders/payments/v1/orders/{order}/payment");
        self.send(path, key, body.clone()).await
    }
    /// The order's payment status, total, amount paid, change and cash.
    pub(super) async fn stored(&self, order: i64) -> sqlx::Result<[String; 5]> {
        let row: (String, String, String, String, String) = sqlx::query_as(
            "SELECT payment_status,CAST(total AS CHAR),CAST(amount_paid AS CHAR),CAST(change_due AS CHAR),
             CAST(COALESCE(cash_amount,0) AS CHAR) FROM pos_orders WHERE business_id=? AND id=?",
        )
        .bind(self.business)
        .bind(order)
        .fetch_one(&self.pool)
        .await?;
        Ok([row.0, row.1, row.2, row.3, row.4])
    }
    /// The sales and the cash sales the drawer has booked.
    async fn booked(&self) -> sqlx::Result<(String, String)> {
        sqlx::query_as(
            "SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR) FROM pos_sessions WHERE id=?",
        )
        .bind(self.till)
        .fetch_one(&self.pool)
        .await
    }
    pub(super) async fn close(self) -> sqlx::Result<()> {
        sqlx::query(
            "DELETE i FROM pos_order_items i JOIN pos_orders o ON i.order_id=o.id WHERE o.business_id=?",
        )
        .bind(self.business)
        .execute(&self.pool)
        .await?;
        for table in [
            "pos_audit_log",
            "pos_refunds",
            "pos_outbox",
            "pos_order_sequences",
            "pos_orders",
            "pos_sessions",
            "pos_locations",
            "erp_products",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=?"
            )))
            .bind(self.business)
            .execute(&self.pool)
            .await?;
        }
        sqlx::query("DELETE FROM businesses WHERE id=?")
            .bind(self.business)
            .execute(&self.pool)
            .await
            .map(|_| ())
    }
}

pub(super) fn key() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_payment_is_taken_when_it_covers_the_total_in_cents() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    for (price, tax, quantity, body, stored) in [
        (
            "1.50",
            11,
            1.0,
            json!({"payment_method": "cash", "amount_paid": 1.665}),
            ["1.67", "1.67", "0.00", "1.67"],
        ),
        (
            "1.50",
            11,
            1.0,
            json!({"payment_method": "card", "amount_paid": 1.665}),
            ["1.67", "1.67", "0.00", "0.00"],
        ),
        (
            "2.71",
            0,
            3.0,
            json!({"payment_method": "cash", "amount_paid": 8.129999999999999}),
            ["8.13", "8.13", "0.00", "8.13"],
        ),
        (
            "2.71",
            0,
            3.0,
            json!({"payment_method": "card", "amount_paid": 8.129999999999999}),
            ["8.13", "8.13", "0.00", "0.00"],
        ),
        // An exact half cent goes to the even cent, in the total and in the payment.
        (
            "3.75",
            10,
            1.0,
            json!({"payment_method": "cash", "amount_paid": 4.125}),
            ["4.12", "4.12", "0.00", "4.12"],
        ),
        // Half a tea at 2.01, and one at 0.67 with 50% tax: just under and just over 1.005.
        (
            "2.01",
            0,
            0.5,
            json!({"payment_method": "cash", "amount_paid": 1.005}),
            ["1.00", "1.00", "0.00", "1.00"],
        ),
        (
            "0.67",
            50,
            1.0,
            json!({"payment_method": "cash", "amount_paid": 1.0050000000000001}),
            ["1.01", "1.01", "0.00", "1.01"],
        ),
        // Two parts, 0.36 by card and 0.69 in cash, added up by the till.
        (
            "1.05",
            0,
            1.0,
            json!({"payment_method": "cash", "amount_paid": 1.0499999999999998, "cash_amount": 0.6899999999999999}),
            ["1.05", "1.05", "0.00", "0.69"],
        ),
        // The change is counted from the same cents.
        (
            "1.50",
            11,
            1.0,
            json!({"payment_method": "cash", "amount_paid": 2.005}),
            ["1.67", "2.00", "0.33", "1.67"],
        ),
    ] {
        let order = shop.sell(price, tax, quantity).await?;
        let (status, answer) = shop.pay(order, &key(), &body).await;
        assert_eq!(status, StatusCode::OK, "{body}: {answer}");
        let [total, paid, change, cash] = stored.map(String::from);
        assert_eq!(
            shop.stored(order).await?,
            ["paid".into(), total, paid, change, cash],
            "{body}"
        );
    }
    // Two sales of 1.67 in cash and one by card, two of 8.13, 4.12, 1.00, 1.01 and 1.05.
    assert_eq!(shop.booked().await?, ("28.45".into(), "18.29".into()));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_payment_under_the_total_is_still_refused() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    let small = shop.sell("1.50", 11, 1.0).await?;
    let large = shop.sell("15.00", 0, 1.0).await?;
    for (order, total, paid) in [(small, "1.67", 1.664), (large, "15.00", 14.99)] {
        for method in ["cash", "card"] {
            let body = json!({"payment_method": method, "amount_paid": paid});
            let (status, answer) = shop.pay(order, &key(), &body).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
            assert_eq!(answer["message"], "Amount paid is less than order total");
            let zero = || "0.00".to_string();
            assert_eq!(
                shop.stored(order).await?,
                ["unpaid".into(), total.into(), zero(), zero(), zero()]
            );
        }
    }
    // The cash part cannot be more than the order, and another business finds no order.
    let body = json!({"payment_method": "cash", "amount_paid": 1.67, "cash_amount": 1.676});
    assert_eq!(
        shop.pay(small, &key(), &body).await.0,
        StatusCode::BAD_REQUEST
    );
    let path = format!("/pos/orders/payments/v1/orders/{small}/payment");
    let body = json!({"payment_method": "cash", "amount_paid": 1.665});
    let (status, _) = shop.send_as(shop.business + 1, path, &key(), body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(shop.booked().await?, ("0.00".into(), "0.00".into()));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_payment_sent_again_with_its_key_is_booked_once() -> sqlx::Result<()> {
    let shop = Branch::open("USD").await?;
    let order = shop.sell("1.50", 11, 1.0).await?;
    let sale = key();
    // A sale taken offline goes out again, with its key, after it was refused.
    let short = json!({"payment_method": "cash", "amount_paid": 1.664});
    assert_eq!(
        shop.pay(order, &sale, &short).await.0,
        StatusCode::BAD_REQUEST
    );
    let body = json!({"payment_method": "cash", "amount_paid": 1.665});
    for _ in 0..2 {
        assert_eq!(shop.pay(order, &sale, &body).await.0, StatusCode::OK);
    }
    // Long after, when the key is forgotten, the order itself refuses a second payment.
    let (status, answer) = shop.pay(order, &key(), &body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(answer["message"], "Order is already paid");
    assert_eq!(shop.booked().await?, ("1.67".into(), "1.67".into()));
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn lira_and_cash_in_two_currencies_are_paid_in_cents_too() -> sqlx::Result<()> {
    let lira = Branch::open("LBP").await?;
    let order = lira.sell("5000", 11, 3.0).await?;
    let body = json!({"payment_method": "cash", "amount_paid": 16650});
    assert_eq!(lira.pay(order, &key(), &body).await.0, StatusCode::OK);
    let amount = || "16650.00".to_string();
    assert_eq!(
        lira.stored(order).await?,
        ["paid".into(), amount(), amount(), "0.00".into(), amount()]
    );
    lira.close().await?;

    // The cash part had more than three decimals, which the count of the notes refuses.
    let shop = Branch::open("USD").await?;
    let order = shop.sell("2.71", 0, 3.0).await?;
    let body = json!({
        "payment_method": "cash", "amount_paid": 8.129999999999999, "cash_amount": 8.129999999999999,
        "cash_tendered": [{"currency": "USD", "amount": 10}],
        "change_given": [{"currency": "USD", "amount": 1.87}]
    });
    let (status, answer) = shop.pay(order, &key(), &body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        shop.stored(order).await?,
        ["paid", "8.13", "8.13", "0.00", "8.13"].map(String::from)
    );
    sqlx::query("DELETE FROM pos_order_cash_lines WHERE business_id=?")
        .bind(shop.business)
        .execute(&shop.pool)
        .await?;
    shop.close().await
}
