use super::*;
use crate::{domain::Error, infrastructure::Store};
use axum::body::Body;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn user(id: i64, business_id: i64, permissions: &[&str]) -> AuthUser {
    AuthUser {
        user_id: id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            apps: vec![EffectiveAppAccess {
                app_id: APP_ERP.into(),
                licensed: true,
                has_access: true,
                permissions: permissions.iter().map(|p| p.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn put(s: &Arc<Purchases>, u: AuthUser, id: i64, body: Value) -> (StatusCode, Value) {
    let request = Request::new(Body::from(body.to_string()));
    let response = match replace_items(
        State(s.clone()),
        Extension(u),
        Path(id.to_string()),
        request,
    )
    .await
    {
        Ok(response) | Err(response) => response,
    };
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn lines(items: &[(i64, f64, f64)]) -> Value {
    json!({"items": items.iter().map(|(product, quantity, cost)| json!({
        "product_id": product.to_string(), "quantity_ordered": quantity, "unit_cost": cost
    })).collect::<Vec<_>>()})
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn direct_create_checks_the_currency_flag_before_writing() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    // The flag and all test data exist only on this fixture connection.
    for table in [
        "erp_purchase_orders",
        "erp_purchase_order_items",
        "erp_suppliers",
        "erp_outbox",
        "business_currencies",
        "business_exchange_rates",
        "feature_flags",
        "feature_targets",
        "feature_rules",
        "feature_rule_conditions",
    ] {
        let ddl = format!(
            "CREATE TEMPORARY TABLE t_{table} LIKE {table}; ALTER TABLE t_{table} RENAME TO {table};"
        );
        sqlx::raw_sql(sqlx::AssertSqlSafe(ddl.as_str()))
            .execute(&pool)
            .await?;
    }
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE businesses(id BIGINT PRIMARY KEY,currency CHAR(3));
         INSERT INTO businesses VALUES(71,'USD');
         CREATE TEMPORARY TABLE erp_products(id BIGINT PRIMARY KEY,business_id BIGINT);
         INSERT INTO erp_products VALUES(40,71);
         INSERT INTO erp_suppliers(id,owner_id,business_id,name) VALUES(7,501,71,'Test Mill');
         INSERT INTO business_currencies(business_id,code,minor_units,created_by) VALUES(71,'LBP',2,501);
         INSERT INTO business_exchange_rates(business_id,code,manual_rate) VALUES(71,'LBP',89500);",
    )
    .execute(&pool)
    .await?;
    let service = Arc::new(Purchases {
        store: Store(pool.clone()),
        tenant: Arc::new(TestTenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    });
    let submit = |id, number: &str, currency: Option<&str>| {
        let mut body = json!({
            "supplier_id": "7", "po_number": number, "expected_delivery": "2027-01-05",
            "tax_amount": 0, "notes": "",
            "items": [{"product_id": "40", "quantity_ordered": 1, "unit_cost": 89500}]
        });
        if let Some(code) = currency {
            body["currency"] = json!(code);
        }
        let state = State(service.clone());
        async move {
            let request = Request::new(Body::from(body.to_string()));
            let actor = Extension(user(id, 71, &["erp:purchasing:create"]));
            match create(state, actor, request).await {
                Ok(response) | Err(response) => response.status(),
            }
        }
    };
    assert_eq!(submit(9, "legacy", None).await, StatusCode::OK);
    assert_eq!(submit(9, "base", Some("USD")).await, StatusCode::OK);
    assert_eq!(submit(9, "absent", Some("LBP")).await, StatusCode::FORBIDDEN);
    sqlx::query("INSERT INTO feature_flags(feature_key,enabled,rollout_percentage) VALUES('app.erp.purchaseCurrency',0,100)")
        .execute(&pool)
        .await?;
    assert_eq!(submit(9, "off", Some("LBP")).await, StatusCode::FORBIDDEN);
    sqlx::query("UPDATE feature_flags SET enabled=1 WHERE feature_key='app.erp.purchaseCurrency'")
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO feature_targets(feature_key,owner_id,enabled) VALUES('app.erp.purchaseCurrency',10,0)")
        .execute(&pool)
        .await?;
    assert_eq!(submit(10, "excluded", Some("LBP")).await, StatusCode::FORBIDDEN);
    assert_eq!(submit(9, "on", Some("LBP")).await, StatusCode::OK);
    let saved = sqlx::query_as::<_, (String, Option<String>, f64)>(
        "SELECT po_number,currency,CAST(exchange_rate AS DOUBLE) FROM erp_purchase_orders ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        saved,
        vec![
            ("legacy".into(), None, 1.),
            ("base".into(), Some("USD".into()), 1.),
            ("on".into(), Some("LBP".into()), 89500.),
        ]
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn only_drafts_have_their_lines_replaced_and_totals_follow_the_stored_lines() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Temporary tables shadow the migrated ones on this single connection. erp_products
    // has a FULLTEXT index, which a temporary table cannot copy, and only its business
    // matters here.
    let mut setup = String::new();
    for table in [
        "erp_purchase_orders",
        "erp_purchase_order_items",
        "erp_suppliers",
        "erp_outbox",
    ] {
        setup.push_str(&format!(
            "CREATE TEMPORARY TABLE t_{table} LIKE {table}; ALTER TABLE t_{table} RENAME TO {table};"
        ));
    }
    setup.push_str(
        "CREATE TEMPORARY TABLE erp_products(id BIGINT PRIMARY KEY, business_id BIGINT);
         INSERT INTO erp_products VALUES (40,71),(41,71),(50,72);
         INSERT INTO erp_suppliers(id,owner_id,business_id,name) VALUES (7,501,71,'Beirut Beans');",
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(setup.as_str()))
        .execute(&pool)
        .await
        .unwrap();
    let store = Store(pool.clone());
    let creator = Actor {
        business: 71,
        id: 503,
        ip: "",
    };
    let order = |number: &str, quantity: f64, cost: f64| CreatePurchaseOrderRequest {
        supplier_id: Some(7),
        po_number: number.into(),
        currency: None,
        tax_amount: 0.5,
        expected_delivery: "2027-01-05".into(),
        notes: String::new(),
        items: vec![CreatePurchaseOrderItemRequest {
            product_id: Some(40),
            quantity_ordered: quantity,
            unit_cost: cost,
        }],
    };
    // A new order's subtotal is the sum of its stored line totals, and a line total is
    // its stored quantity times its stored cost: 0.335 is stored as 0.34, so 3 x 0.34 is
    // 1.02, where adding unrounded floats gave a subtotal of 1.00.
    let id = store
        .create(&creator, order("PO-1", 3., 0.335))
        .await
        .unwrap();
    let created = store.get(71, id).await.unwrap();
    assert_eq!(
        (created.items[0].total_cost, created.subtotal, created.total),
        (1.02, 1.02, 1.52)
    );
    sqlx::query("UPDATE erp_purchase_orders SET updated_at='2026-01-01 00:00:00' WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await
        .unwrap();
    let s = Arc::new(Purchases {
        store,
        tenant: Arc::new(TestTenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    });
    let editor = user(9, 71, &["erp:purchasing:create"]);
    let facts = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM erp_outbox WHERE JSON_EXTRACT(payload,'$.action')='items_changed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let (code, _) = put(
        &s,
        user(9, 71, &["erp:purchasing:view"]),
        id,
        lines(&[(41, 1., 1.)]),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    let edit = lines(&[(41, 1.5, 4.), (40, 3., 0.335)]);
    let (code, body) = put(&s, editor.clone(), id, edit.clone()).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let edited = s.store.get(71, id).await.unwrap();
    let mut stored: Vec<_> = edited
        .items
        .iter()
        .map(|i| {
            (
                i.id,
                i.product_id,
                i.quantity_ordered,
                i.unit_cost,
                i.total_cost,
            )
        })
        .collect();
    stored.sort_by_key(|line| line.0);
    assert_eq!(
        stored
            .iter()
            .map(|l| (l.1, l.2, l.3, l.4))
            .collect::<Vec<_>>(),
        [(41, 1.5, 4., 6.), (40, 3., 0.34, 1.02)]
    );
    assert_eq!((edited.subtotal, edited.total), (7.02, 7.52));
    assert_ne!(edited.updated_at, "2026-01-01T00:00:00Z");
    assert_eq!(facts().await, 1);
    let fact: Value = serde_json::from_str(
        &sqlx::query_scalar::<_, String>(
            "SELECT CAST(payload AS CHAR) FROM erp_outbox WHERE JSON_EXTRACT(payload,'$.action')='items_changed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
    )
    .unwrap();
    assert_eq!(fact["actor_id"], 9);
    assert_eq!(fact["old_values"]["subtotal"], 1.02);
    assert_eq!(fact["new_values"]["subtotal"], 7.02);

    // Saving the same lines again writes nothing and adds nothing to the history.
    let (code, _) = put(&s, editor.clone(), id, edit.clone()).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(facts().await, 1);
    // MySQL decides what "the same" means: 1.005 is stored as 1.01, though the float
    // rounds down to 1.00, so sending 1.005 twice changes the lines once.
    let odd = lines(&[(41, 1.5, 4.), (40, 3., 1.005)]);
    for _ in 0..2 {
        let (code, body) = put(&s, editor.clone(), id, odd.clone()).await;
        assert_eq!(code, StatusCode::OK, "{body}");
    }
    assert_eq!(facts().await, 2);
    let stored = s.store.get(71, id).await.unwrap();
    assert_eq!(
        (
            stored.items[1].unit_cost,
            stored.items[1].total_cost,
            stored.subtotal
        ),
        (1.01, 3.03, 9.03)
    );

    for (body, why) in [
        (json!({"items": []}), "no lines"),
        (lines(&[(40, 0., 1.)]), "zero quantity"),
        (lines(&[(40, 0.0004, 1.)]), "quantity stored as zero"),
        (lines(&[(40, 1., -1.)]), "negative cost"),
        (lines(&[(40, 10_000_000., 1.)]), "quantity too large"),
        (lines(&[(40, 1_000_000., 1_000.)]), "line total too large"),
        (
            lines(&[(40, 1., 99_999_999.99)]),
            "total with the stored tax too large",
        ),
        (
            json!({"items": vec![json!({"product_id": "40", "quantity_ordered": 1, "unit_cost": 1}); 501]}),
            "too many lines",
        ),
    ] {
        let (code, body) = put(&s, editor.clone(), id, body).await;
        assert_eq!(code, StatusCode::BAD_REQUEST, "{why}: {body}");
    }
    // A product of another business, and an order of another business.
    let (code, _) = put(&s, editor.clone(), id, lines(&[(50, 1., 1.)])).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _) = put(
        &s,
        user(9, 72, &["erp:purchasing:create"]),
        id,
        lines(&[(50, 1., 1.)]),
    )
    .await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    assert_eq!(facts().await, 2);

    // Whoever last edited the lines cannot approve them, like the creator.
    let approve = UpdatePurchaseOrderStatusBody {
        status: "approved".into(),
        ..Default::default()
    };
    let edited_by = Actor {
        business: 71,
        id: 9,
        ip: "",
    };
    assert!(matches!(
        s.store.change(&edited_by, id, approve.clone(), true).await,
        Err(Error::SelfApproval)
    ));
    // The status route approves only with the approval permission, and not for the editor.
    let approve_by_status = |u: AuthUser| {
        let s = s.clone();
        async move {
            let request = Request::new(Body::from(json!({"status": "approved"}).to_string()));
            match status(State(s), Extension(u), Path(id.to_string()), request).await {
                Ok(response) | Err(response) => response.status(),
            }
        }
    };
    assert_eq!(
        approve_by_status(user(9, 71, &["erp:purchasing:create"])).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        approve_by_status(user(
            9,
            71,
            &["erp:purchasing:create", "erp:purchasing:approve"]
        ))
        .await,
        StatusCode::FORBIDDEN
    );
    let send = UpdatePurchaseOrderStatusBody {
        status: "sent".into(),
        ..Default::default()
    };
    s.store.change(&creator, id, send, false).await.unwrap();
    // Once sent, the lines are fixed.
    let (code, body) = put(&s, editor.clone(), id, lines(&[(40, 1., 1.)])).await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    let owner = Actor {
        business: 71,
        id: 501,
        ip: "",
    };
    s.store.change(&owner, id, approve, true).await.unwrap();
    let (code, _) = put(&s, editor.clone(), id, lines(&[(40, 1., 1.)])).await;
    assert_eq!(code, StatusCode::CONFLICT);

    // A draft that somehow has stock received on it is not edited either.
    let other = s
        .store
        .create(&creator, order("PO-2", 2., 1.))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE erp_purchase_order_items SET quantity_received=1 WHERE purchase_order_id=?",
    )
    .bind(other)
    .execute(&pool)
    .await
    .unwrap();
    let (code, _) = put(&s, editor, other, lines(&[(40, 3., 1.)])).await;
    assert_eq!(code, StatusCode::CONFLICT);
    assert_eq!(facts().await, 2);
}
