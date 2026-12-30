use super::*;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn register_gift_settlement_blocks_refunds_on_every_route() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "pos_sessions",
        "pos_orders",
        "pos_refunds",
        "pos_audit_log",
        "pos_outbox",
    ] {
        let create = if table == "pos_orders" {
            // MySQL excludes full text indexes from temporary tables.
            "CREATE TEMPORARY TABLE test_pos_orders SELECT * FROM pos_orders LIMIT 0;
         ALTER TABLE test_pos_orders MODIFY id BIGINT NOT NULL AUTO_INCREMENT PRIMARY KEY"
                .into()
        } else {
            format!("CREATE TEMPORARY TABLE test_{table} LIKE {table}")
        };
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "{create}; ALTER TABLE test_{table} RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    let session = open_session(&pool, 71).await?;
    let sale = order(&pool, 71, Some(session), true).await?;
    let legacy = order(&pool, 71, Some(session), true).await?;
    // The cashier refunds only at location 1, where this sale was made.
    sqlx::query("UPDATE pos_orders SET location_id=1 WHERE business_id=71 AND id=?")
        .bind(sale)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,entity_id)
                VALUES(71,1,1,'gift_card.settled','order',?),(72,1,1,'gift_card.settled','order',?)")
        .bind(sale).bind(legacy).execute(&pool).await?;
    let gate = Arc::new(Gate::new("test", Arc::new(NoAccess)));
    let repo = Arc::new(SqlOrders(pool.clone()));
    let app = settlement_app(repo.clone(), gate.clone());
    let path = format!("/pos/orders/refunds/v1/orders/{sale}/refund");
    let full = r#"{"reason":"returned","amount":20}"#;
    let partial = r#"{"reason":"returned","amount":5}"#;
    for (role, status) in [
        ("member", StatusCode::FORBIDDEN),
        ("cashier", StatusCode::CONFLICT),
        ("admin", StatusCode::CONFLICT),
        ("owner", StatusCode::CONFLICT),
    ] {
        assert_eq!(
            post(app.clone(), cashier(71, role), path.clone(), partial).await,
            status,
            "{role}"
        );
    }
    for route in [
        path,
        format!("/pos/orders/{sale}/refund/approve"),
        format!("/pos/orders/{sale}/refund/override"),
    ] {
        for body in [partial, full] {
            assert_eq!(
                post(app.clone(), cashier(71, "owner"), route.clone(), body).await,
                StatusCode::CONFLICT
            );
        }
    }
    let state: (String, String, i64, i64) = sqlx::query_as(
        "SELECT o.payment_status,CAST(s.total_refunds AS CHAR),
          (SELECT COUNT(*) FROM pos_refunds WHERE business_id=o.business_id AND order_id=o.id),
          (SELECT COUNT(*) FROM pos_outbox WHERE business_id=o.business_id AND subject_id=o.id)
        FROM pos_orders o JOIN pos_sessions s ON s.id=o.session_id AND s.business_id=o.business_id
        WHERE o.business_id=71 AND o.id=?",
    )
    .bind(sale)
    .fetch_one(&pool)
    .await?;
    assert_eq!(state, ("paid".into(), "0.00".into(), 0, 0));

    // A matching order reference from another business cannot block a legacy refund.
    let user = cashier(71, "owner");
    let change = Change {
        business: 71,
        user: &user,
        id: legacy,
        gate: &gate,
        token: "",
        edit: Reversal {
            reason: "returned".into(),
            note: String::new(),
            refund: Some(Refund {
                amount: 5.,
                cash: None,
                key: None,
            }),
            approval: "",
            scope: onion_platform::auth::PosLocationScope::BusinessWide,
        },
    };
    assert!(matches!(repo.reverse(change).await, Ok(Some(_))));
    Ok(())
}
