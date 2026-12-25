use super::refund_entry::{drawer, member, refund, refund_app};
use super::*;

// Every amount here overflowed decimal(10,2).
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_lira_sale_is_created_paid_in_cash_and_refunded_in_full() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let other = business + 1;
    let app = refund_app(&pool);
    let mut tills = Vec::new();
    let mut products = Vec::new();
    for b in [business, other] {
        let location = i64::try_from(
            sqlx::query("INSERT INTO pos_locations(owner_id,business_id,name,currency) VALUES(?,?,'Till','LBP')")
                .bind(b).bind(b).execute(&pool).await?.last_insert_id(),
        ).unwrap();
        tills.push((location, drawer(&pool, b, b, location).await?));
        products.push(
            sqlx::query("INSERT INTO erp_products(owner_id,business_id,name,sale_price,tax_rate,is_active,is_supply) VALUES(?,?,'Generator',60000000,0,TRUE,FALSE)")
                .bind(b).bind(b).execute(&pool).await?.last_insert_id(),
        );
    }
    let (location, till) = tills[0];
    let send = |path: String, body: serde_json::Value| {
        let app = app.clone().layer(Extension(member(business, "owner")));
        async move {
            let response = app
                .oneshot(
                    Request::post(path)
                        .header("Idempotency-Key", uuid::Uuid::new_v4().to_string())
                        .body(Body::from(body.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
            assert_eq!(status, StatusCode::OK, "{bytes:?}");
        }
    };
    send(
        "/pos/orders/v1/orders".into(),
        serde_json::json!({
            "session_id": till.to_string(), "location_id": location.to_string(), "type": "takeaway",
            "items": [{"menu_item_id": products[0].to_string(), "quantity": 2}]
        }),
    )
    .await;
    let sale: i64 = sqlx::query_scalar("SELECT id FROM pos_orders WHERE business_id=?")
        .bind(business)
        .fetch_one(&pool)
        .await?;
    send(
        format!("/pos/orders/payments/v1/orders/{sale}/payment"),
        serde_json::json!({"payment_method": "cash", "amount_paid": 150_000_000}),
    )
    .await;
    let sold: (String, String, String, String) = sqlx::query_as(
        "SELECT CAST(o.total AS CHAR),CAST(o.amount_paid AS CHAR),CAST(o.change_due AS CHAR),CAST(i.total AS CHAR)
        FROM pos_orders o JOIN pos_order_items i ON i.order_id=o.id WHERE o.business_id=? AND o.id=?",
    )
    .bind(business)
    .bind(sale)
    .fetch_one(&pool)
    .await?;
    let lira = |amount: &str| format!("{amount}000000.00");
    assert_eq!(sold, (lira("120"), lira("150"), lira("30"), lira("120")));
    let session = |b: i64, id: i64| {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),CAST(total_refunds AS CHAR)
            FROM pos_sessions WHERE business_id=? AND id=?",
        )
        .bind(b)
        .bind(id)
        .fetch_one(&pool)
    };
    assert_eq!(
        session(business, till).await?,
        (lira("120"), lira("120"), "0.00".into())
    );
    let (status, _) = refund(
        &app,
        member(business, "owner"),
        sale,
        Some("lira"),
        120_000_000.,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(session(business, till).await?.2, lira("120"));
    let refunded: Vec<String> =
        sqlx::query_scalar("SELECT CAST(amount AS CHAR) FROM pos_refunds WHERE business_id=?")
            .bind(business)
            .fetch_all(&pool)
            .await?;
    assert_eq!(refunded, [lira("120")]);
    let zero = || "0.00".to_string();
    assert_eq!(session(other, tills[1].1).await?, (zero(), zero(), zero()));

    sqlx::query("DELETE i FROM pos_order_items i JOIN pos_orders o ON i.order_id=o.id WHERE o.business_id=?")
        .bind(business)
        .execute(&pool)
        .await?;
    for table in [
        "pos_refunds",
        "pos_audit_log",
        "pos_outbox",
        "pos_order_sequences",
        "pos_orders",
        "pos_sessions",
        "pos_locations",
        "erp_products",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(business)
        .bind(other)
        .execute(&pool)
        .await?;
    }
    Ok(())
}
