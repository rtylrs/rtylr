use super::refund_entry::{drawer, limited, member, refund_app};
use super::*;
use serde_json::{json, Value};

async fn send(
    app: &Router,
    user: AuthUser,
    path: String,
    key: &str,
    body: Value,
) -> (StatusCode, String) {
    let response = app
        .clone()
        .layer(Extension(user))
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
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn pay(
    app: &Router,
    user: AuthUser,
    order: i64,
    key: &str,
    body: Value,
) -> (StatusCode, String) {
    let path = format!("/pos/orders/payments/v1/orders/{order}/payment");
    send(app, user, path, key, body).await
}

fn fresh() -> String {
    uuid::Uuid::new_v4().to_string()
}

async fn events(pool: &MySqlPool, business: i64, order: i64) -> sqlx::Result<Vec<Value>> {
    sqlx::query_scalar(
        "SELECT payload FROM pos_outbox WHERE business_id=? AND subject_type='pos_order' AND subject_id=? AND event_type='pos_order_paid'",
    )
    .bind(business)
    .bind(order)
    .fetch_all(pool)
    .await
}

async fn payment_status(pool: &MySqlPool, order: i64) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT CAST(payment_status AS CHAR) FROM pos_orders WHERE id=?")
        .bind(order)
        .fetch_one(pool)
        .await
}

async fn clean(pool: &MySqlPool, business: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE i FROM pos_order_items i JOIN pos_orders o ON i.order_id=o.id WHERE o.business_id IN (?,?)")
        .bind(business)
        .bind(business + 1)
        .execute(pool)
        .await?;
    for table in [
        "pos_audit_log",
        "pos_outbox",
        "pos_order_sequences",
        "pos_orders",
        "pos_tables",
        "pos_sessions",
        "pos_locations",
        "erp_products",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(business)
        .bind(business + 1)
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_free_sale_is_paid_once_counts_its_stock_and_frees_the_table() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let app = refund_app(&pool);
    let id =
        |result: sqlx::mysql::MySqlQueryResult| i64::try_from(result.last_insert_id()).unwrap();
    let mut sales = Vec::new();
    for b in [business, business + 1] {
        let location = id(sqlx::query(
            "INSERT INTO pos_locations(owner_id,business_id,name,currency) VALUES(?,?,'Till','USD')",
        )
        .bind(b)
        .bind(b)
        .execute(&pool)
        .await?);
        let till = drawer(&pool, b, b, location).await?;
        let product = id(sqlx::query("INSERT INTO erp_products(owner_id,business_id,name,sale_price,tax_rate,is_active,is_supply) VALUES(?,?,'Sample',0,0,TRUE,FALSE)")
            .bind(b).bind(b).execute(&pool).await?);
        let created = send(
            &app,
            member(b, "owner"),
            "/pos/orders/v1/orders".into(),
            &fresh(),
            json!({
                "session_id": till.to_string(), "location_id": location.to_string(), "type": "takeaway",
                "items": [{"menu_item_id": product.to_string(), "quantity": 2}]
            }),
        )
        .await;
        assert_eq!(created.0, StatusCode::OK, "{}", created.1);
        let sale: i64 = sqlx::query_scalar("SELECT id FROM pos_orders WHERE business_id=?")
            .bind(b)
            .fetch_one(&pool)
            .await?;
        let table = id(sqlx::query("INSERT INTO pos_tables(owner_id,business_id,location_id,name,status,current_session_order_id) VALUES(?,?,?,'T1','occupied',?)")
            .bind(b).bind(b).bind(location).bind(sale).execute(&pool).await?);
        sqlx::query("UPDATE pos_orders SET type='dine_in',table_id=? WHERE business_id=? AND id=?")
            .bind(table)
            .bind(b)
            .bind(sale)
            .execute(&pool)
            .await?;
        sales.push((location, till, product, sale, table));
    }
    let (location, till, product, sale, table) = sales[0];
    let other = sales[1];
    let free = || json!({"payment_method": "cash", "amount_paid": 0});

    let refused = pay(
        &app,
        cashier(business, "unprivileged"),
        sale,
        &fresh(),
        free(),
    )
    .await;
    assert_eq!(refused.0, StatusCode::FORBIDDEN);
    let elsewhere = other.0.to_string();
    let elsewhere = limited(business, &[("pos:orders:create", &[elsewhere.as_str()])]);
    let refused = pay(&app, elsewhere, sale, &fresh(), free()).await;
    assert_eq!(refused.0, StatusCode::FORBIDDEN, "{}", refused.1);
    for role in ["owner", "admin"] {
        let foreign = pay(&app, member(business, role), other.3, &fresh(), free()).await;
        assert_eq!(foreign.0, StatusCode::NOT_FOUND, "{}", foreign.1);
    }
    assert_eq!(payment_status(&pool, sale).await?, "unpaid");
    assert!(events(&pool, business, sale).await?.is_empty());

    let here = location.to_string();
    let cashier = limited(business, &[("pos:orders:create", &[here.as_str()])]);
    let key = fresh();
    for _ in 0..2 {
        let paid = pay(&app, cashier.clone(), sale, &key, free()).await;
        assert_eq!(paid.0, StatusCode::OK, "{}", paid.1);
    }
    for role in ["owner", "admin"] {
        let again = pay(&app, member(business, role), sale, &fresh(), free()).await;
        assert_eq!(again.0, StatusCode::CONFLICT, "{}", again.1);
        assert!(again.1.contains("Order is already paid"), "{}", again.1);
    }

    let stored: (String, String, String, String, String, String, i64) = sqlx::query_as(
        "SELECT CAST(status AS CHAR),CAST(payment_status AS CHAR),CAST(payment_method AS CHAR),CAST(amount_paid AS CHAR),
         CAST(change_due AS CHAR),CAST(cash_amount AS CHAR),CAST(paid_at IS NOT NULL AS SIGNED) FROM pos_orders WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(sale)
    .fetch_one(&pool)
    .await?;
    let zero = || "0.00".to_string();
    assert_eq!(
        stored,
        (
            "paid".into(),
            "paid".into(),
            "cash".into(),
            zero(),
            zero(),
            zero(),
            1
        )
    );
    let stock = events(&pool, business, sale).await?;
    assert_eq!(stock.len(), 1);
    assert_eq!(
        stock[0]["items"],
        json!([{"product_id": product, "quantity": 2.0}])
    );
    let freed = |b: i64, table: i64| {
        sqlx::query_as::<_, (String, Option<i64>)>(
            "SELECT CAST(status AS CHAR),current_session_order_id FROM pos_tables WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(table)
        .fetch_one(&pool)
    };
    assert_eq!(freed(business, table).await?, ("available".into(), None));
    let totals = |b: i64, till: i64| {
        sqlx::query_as::<_, (i64, String, String)>(
            "SELECT CAST(total_orders AS SIGNED),CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR) FROM pos_sessions WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(till)
        .fetch_one(&pool)
    };
    assert_eq!(totals(business, till).await?, (1, zero(), zero()));

    assert_eq!(payment_status(&pool, other.3).await?, "unpaid");
    assert!(events(&pool, business + 1, other.3).await?.is_empty());
    assert_eq!(
        freed(business + 1, other.4).await?,
        ("occupied".into(), Some(other.3))
    );
    assert_eq!(totals(business + 1, other.1).await?.0, 0);
    clean(&pool, business).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_payment_of_zero_is_refused_when_something_is_owed_or_not_known() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let app = refund_app(&pool);
    for (total, method, amount, reason) in [
        (
            Some("0.01"),
            "cash",
            0.,
            "Amount paid is less than order total",
        ),
        (
            Some("0.01"),
            "card",
            0.,
            "Amount paid is less than order total",
        ),
        (Some("-1.00"), "cash", 0., "Order total cannot be negative"),
        (Some("-1.00"), "cash", 5., "Order total cannot be negative"),
        (
            Some("0.00"),
            "cash",
            -1.,
            "amount_paid must be greater than or equal to 0",
        ),
        (
            Some("0.00"),
            "on_account",
            0.,
            "amount_paid must be greater than 0",
        ),
        (Some("0.00"), "on_account", 1., "nothing to put on account"),
        (None, "cash", 0., "Order total could not be read"),
        (None, "cash", 20., "Order total could not be read"),
        (None, "on_account", 20., "Order total could not be read"),
    ] {
        let sale = order(&pool, business, None, false).await?;
        sqlx::query("UPDATE pos_orders SET total=? WHERE business_id=? AND id=?")
            .bind(total)
            .bind(business)
            .bind(sale)
            .execute(&pool)
            .await?;
        let body = json!({"payment_method": method, "amount_paid": amount});
        let refused = pay(&app, member(business, "owner"), sale, &fresh(), body).await;
        let case = format!("{total:?} {method} {amount}: {}", refused.1);
        assert_eq!(refused.0, StatusCode::BAD_REQUEST, "{case}");
        assert!(refused.1.contains(reason), "{case}");
        assert_eq!(payment_status(&pool, sale).await?, "unpaid", "{case}");
        assert!(events(&pool, business, sale).await?.is_empty(), "{case}");
    }
    // A repeated payment hears that the order is paid, whatever became of its total.
    for method in ["cash", "card", "on_account"] {
        let sale = order(&pool, business, None, true).await?;
        sqlx::query("UPDATE pos_orders SET total=NULL WHERE business_id=? AND id=?")
            .bind(business)
            .bind(sale)
            .execute(&pool)
            .await?;
        let body = json!({"payment_method": method, "amount_paid": 20});
        let again = pay(&app, member(business, "owner"), sale, &fresh(), body).await;
        assert_eq!(again.0, StatusCode::CONFLICT, "{method}: {}", again.1);
        assert!(
            again.1.contains("Order is already paid"),
            "{method}: {}",
            again.1
        );
    }
    clean(&pool, business).await
}
