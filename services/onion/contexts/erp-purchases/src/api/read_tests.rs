use super::*;
use crate::infrastructure::Store;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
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

fn user(business_id: i64, is_owner: bool, is_admin: bool, view: bool) -> AuthUser {
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner,
            is_admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_ERP.into(),
                licensed: true,
                has_access: true,
                permissions: if view {
                    vec!["erp:purchasing:view".into()]
                } else {
                    vec![]
                },
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn get(s: &Arc<Purchases>, u: AuthUser, id: &str) -> (StatusCode, Value) {
    let response = match read(State(s.clone()), Extension(u), Path(id.into())).await {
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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn order_detail_names_its_creator_and_location_only_within_the_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // Temporary tables shadow the migrated ones on this single connection, so
    // the real column types are decoded without leaving rows behind.
    let mut setup = String::new();
    for table in [
        "erp_purchase_orders",
        "erp_purchase_order_items",
        "users",
        "businesses",
        "authorization_business_members",
        "pos_locations",
    ] {
        setup.push_str(&format!(
            "CREATE TEMPORARY TABLE t_{table} LIKE {table}; ALTER TABLE t_{table} RENAME TO {table};"
        ));
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(setup.as_str()))
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO businesses(id,name,owner_id) VALUES (71,'Two Shots',501),(72,'Other',502);
         INSERT INTO users(id,email,password_hash,full_name) VALUES
           (501,'owner@example.test','x','Rana Haddad'),(503,'staff@example.test','x','Karim Aoun'),
           (502,'other@example.test','x','Outsider'),(504,'blank@example.test','x',NULL);
         INSERT INTO authorization_business_members(business_id,user_id) VALUES (71,503),(71,504),(72,502);
         INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES (31,501,71,'Jounieh Roastery'),(32,502,72,'Foreign Bar');
         INSERT INTO erp_purchase_orders(id,owner_id,business_id,supplier_id,po_number,status,subtotal,tax_amount,total,expected_delivery,received_at,notes,created_by,created_at,updated_at,destination_location_id) VALUES
           (1,501,71,7,'PO-JR-1119-01','partial',12.50,1.25,13.75,'2026-11-20','2026-11-21 08:30:00','Back door',503,'2026-11-19 10:00:00','2026-11-21 08:30:00',31),
           (2,501,71,7,'PO-2','draft',0,0,0,NULL,NULL,NULL,502,'2026-11-19 11:00:00',NULL,32),
           (3,501,71,7,'PO-3','draft',0,0,0,NULL,NULL,NULL,NULL,NULL,NULL,NULL),
           (4,502,72,8,'PO-X','sent',5,0,5,NULL,NULL,'',502,'2026-11-19 12:00:00',NULL,32),
           (5,501,71,7,'PO-5','draft',0,0,0,NULL,NULL,'',504,'2026-11-19 13:00:00',NULL,NULL);
         INSERT INTO erp_purchase_order_items(id,purchase_order_id,product_id,quantity_ordered,quantity_received,unit_cost,total_cost) VALUES
           (11,1,40,2.500,1.000,4.00,10.00),(12,1,41,1.000,NULL,2.50,2.50);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let s = Arc::new(Purchases {
        store: Store(pool),
        tenant: Arc::new(TestTenant),
        backplane: Arc::new(Backplane::from_env().unwrap()),
    });

    for caller in [
        user(71, true, false, false),
        user(71, false, true, false),
        user(71, false, false, true),
    ] {
        let (status, body) = get(&s, caller, "1").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let po = &body["purchase_order"];
        assert_eq!(po["po_number"], "PO-JR-1119-01");
        assert_eq!(po["status"], "partial");
        assert_eq!(po["total"].as_f64(), Some(13.75));
        assert_eq!(po["expected_delivery"], "2026-11-20");
        assert_eq!(po["received_at"], "2026-11-21T08:30:00Z");
        assert_eq!(po["created_at"], "2026-11-19T10:00:00Z");
        assert_eq!(po["notes"], "Back door");
        let items = po["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        // The wire format omits zero numbers.
        let number = |line: usize, field: &str| items[line][field].as_f64().unwrap_or(0.);
        assert_eq!(
            (
                number(0, "quantity_ordered"),
                number(0, "quantity_received"),
                number(0, "unit_cost"),
                number(0, "total_cost"),
            ),
            (2.5, 1., 4., 10.)
        );
        assert_eq!(number(1, "quantity_received"), 0.);
        assert_eq!(body["created_by_name"], "Karim Aoun");
        assert_eq!(body["destination_location_name"], "Jounieh Roastery");
    }

    let (status, _) = get(&s, user(71, false, false, false), "1").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Another business cannot read the order, even with the permission.
    let (status, _) = get(&s, user(72, false, false, true), "1").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = get(&s, user(72, true, false, false), "1").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A creator or location from another business is not named.
    let (status, body) = get(&s, user(71, true, false, false), "2").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("created_by_name").is_none(), "{body}");
    assert!(body.get("destination_location_name").is_none(), "{body}");

    // Nullable creator, location, dates and notes.
    let (status, body) = get(&s, user(71, true, false, false), "3").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("created_by_name").is_none(), "{body}");
    assert!(body.get("destination_location_name").is_none(), "{body}");
    assert!(body["purchase_order"].get("expected_delivery").is_none());

    // A member without a recorded name is left unnamed rather than blank.
    let (status, body) = get(&s, user(71, true, false, false), "5").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("created_by_name").is_none(), "{body}");

    let (status, body) = get(&s, user(72, false, false, true), "4").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["created_by_name"], "Outsider");
    assert_eq!(body["destination_location_name"], "Foreign Bar");
}
