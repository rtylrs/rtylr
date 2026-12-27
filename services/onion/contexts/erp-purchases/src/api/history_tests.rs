use super::*;
use crate::infrastructure::Store;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    eventbus::Event,
    tenant::TenantResolver,
};
use serde_json::Value;
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn user(business_id: i64, permissions: &[&str]) -> AuthUser {
    AuthUser {
        user_id: 9,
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

async fn get(s: &Arc<Purchases>, u: AuthUser, id: i64) -> (StatusCode, Value) {
    let response = match history(State(s.clone()), Extension(u), Path(id.to_string())).await {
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

fn kinds(body: &Value) -> Vec<(String, Option<String>, bool)> {
    body["events"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|event| {
            (
                event["kind"].as_str().unwrap_or_default().to_string(),
                event["actor_name"].as_str().map(str::to_string),
                event["has_actor"].as_bool().unwrap_or(false),
            )
        })
        .collect()
}

/// Moves what the order writer put in `erp_outbox` into `activity_log`, as the worker does.
async fn project(pool: &sqlx::MySqlPool) {
    let rows = sqlx::query_as::<_, (i64, i64, String, i64, String, chrono::NaiveDateTime)>(
        "SELECT CAST(id AS SIGNED),business_id,subject_type,subject_id,CAST(payload AS CHAR),
                CAST(occurred_at AS DATETIME) FROM erp_outbox ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    for (id, business_id, subject_type, subject_id, payload, occurred_at) in rows {
        let event = Event {
            id: id as u64,
            business_id,
            event_type: "entity_mutated".into(),
            subject_type,
            subject_id,
            occurred_at,
            payload,
            dedupe_key: String::new(),
        };
        onion_activity::infrastructure::record_fact(pool, &event)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn order_history_shows_who_moved_the_order_within_the_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Temporary tables shadow the migrated ones on this single connection.
    let mut setup = String::new();
    for table in [
        "erp_purchase_orders",
        "erp_purchase_order_items",
        "erp_suppliers",
        "erp_outbox",
        "activity_log",
        "users",
        "businesses",
        "authorization_business_members",
    ] {
        setup.push_str(&format!(
            "CREATE TEMPORARY TABLE t_{table} LIKE {table}; ALTER TABLE t_{table} RENAME TO {table};"
        ));
    }
    // erp_products has a FULLTEXT index, which a temporary table cannot copy; the order
    // writer only checks that its products belong to the business.
    setup.push_str(
        "CREATE TEMPORARY TABLE erp_products(id BIGINT PRIMARY KEY, business_id BIGINT);",
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(setup.as_str()))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO businesses(id,name,owner_id) VALUES (71,'Two Shots',501),(72,'Other',502);
         INSERT INTO users(id,email,password_hash,full_name) VALUES
           (501,'owner@example.test','x','Rana Haddad'),(503,'staff@example.test','x','Karim Aoun'),
           (502,'other@example.test','x','Outsider'),(505,'gone@example.test','x','Maya Saad');
         INSERT INTO authorization_business_members(business_id,user_id,status) VALUES
           (71,503,'active'),(72,502,'active'),(71,505,'revoked');
         INSERT INTO erp_suppliers(id,owner_id,business_id,name) VALUES (7,501,71,'Beirut Beans');
         INSERT INTO erp_products(id,business_id) VALUES (40,71);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let store = Store(pool.clone());
    let staff = Actor {
        business: 71,
        id: 503,
        ip: "",
    };
    let owner = Actor {
        business: 71,
        id: 501,
        ip: "",
    };
    let order = |number: &str| CreatePurchaseOrderRequest {
        supplier_id: Some(7),
        po_number: number.into(),
        currency: None,
        tax_amount: 0.,
        expected_delivery: "2027-01-05".into(),
        notes: String::new(),
        items: vec![CreatePurchaseOrderItemRequest {
            product_id: Some(40),
            quantity_ordered: 6.,
            unit_cost: 2.5,
        }],
    };
    let status = |status: &str| UpdatePurchaseOrderStatusBody {
        status: status.into(),
        ..Default::default()
    };
    let id = store.create(&staff, order("PO-1")).await.unwrap();
    let more = [CreatePurchaseOrderItemRequest {
        product_id: Some(40),
        quantity_ordered: 8.,
        unit_cost: 2.5,
    }];
    assert!(store.replace_items(&staff, id, &more).await.unwrap());
    store
        .change(&staff, id, status("sent"), false)
        .await
        .unwrap();
    store
        .change(&owner, id, status("approved"), true)
        .await
        .unwrap();
    let cancelled = store.create(&owner, order("PO-2")).await.unwrap();
    store
        .change(&owner, cancelled, status("cancelled"), false)
        .await
        .unwrap();
    project(&pool).await;
    // Receipts move stock, which this test leaves to the receiving tests: their facts are
    // written as the worker would. Plus a change by someone who has left, one by the
    // system, a kind the page has no name for, and rows that belong to something else.
    sqlx::query(
        "INSERT INTO activity_log(owner_id,business_id,app,entity_type,entity_id,action,user_id,new_values,created_at) VALUES
           (71,71,'erp','purchase_order',?,'received',502,'{\"status\":\"partial\"}','2030-01-01 09:00:00'),
           (71,71,'erp','purchase_order',?,'received',NULL,'{\"status\":\"received\"}','2030-01-01 10:00:00'),
           (71,71,'erp','purchase_order',?,'notes_changed',505,NULL,'2030-01-01 11:00:00'),
           (72,72,'erp','purchase_order',?,'received',502,'{\"status\":\"received\"}','2030-01-01 12:00:00'),
           (71,71,'hub','purchase_order',?,'received',503,'{\"status\":\"received\"}','2030-01-01 12:00:00'),
           (71,71,'erp','supplier',?,'created',503,NULL,'2030-01-01 12:00:00')",
    )
    .bind(id)
    .bind(id)
    .bind(id)
    .bind(id)
    .bind(id)
    .bind(id)
    .execute(&pool)
    .await
    .unwrap();
    let s = Arc::new(Purchases {
        store,
        tenant: Arc::new(TestTenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    });

    let (code, body) = get(&s, user(71, &["erp:purchasing:view"]), id).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    let named = |name: &str| Some(name.to_string());
    assert_eq!(
        kinds(&body),
        [
            ("created".into(), named("Karim Aoun"), true),
            ("edited".into(), named("Karim Aoun"), true),
            ("sent".into(), named("Karim Aoun"), true),
            ("approved".into(), named("Rana Haddad"), true),
            ("partially_received".into(), None, true),
            ("received".into(), None, false),
            // A revoked member is still named for what they did.
            ("other".into(), named("Maya Saad"), true),
        ]
    );
    let first = body["events"][0]["occurred_at"].as_str().unwrap();
    assert!(first.ends_with('Z') && first.len() == 20, "{first}");
    assert_eq!(body["events"][4]["occurred_at"], "2030-01-01T09:00:00Z");

    let (code, body) = get(&s, user(71, &["erp:purchasing:view"]), cancelled).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(
        kinds(&body),
        [
            ("created".into(), named("Rana Haddad"), true),
            ("cancelled".into(), named("Rana Haddad"), true),
        ]
    );

    // An order with nothing recorded has an empty history, not an error.
    sqlx::query(
        "INSERT INTO erp_purchase_orders(id,owner_id,business_id,supplier_id,po_number,status) VALUES (9001,501,71,7,'PO-OLD','draft')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let (code, body) = get(&s, user(71, &["erp:purchasing:view"]), 9001).await;
    assert_eq!(code, StatusCode::OK, "{body}");
    assert_eq!(kinds(&body), []);

    let (code, _) = get(&s, user(71, &[]), id).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    // Another business cannot read the history, even with the permission.
    let (code, _) = get(&s, user(72, &["erp:purchasing:view"]), id).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
    let (code, _) = get(&s, user(71, &["erp:purchasing:view"]), 987_654_321).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}
