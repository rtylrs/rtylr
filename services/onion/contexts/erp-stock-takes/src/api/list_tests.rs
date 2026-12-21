use super::*;
use crate::infrastructure::SqlxStockTakeRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn stock_take_history_preserves_timestamps_permissions_and_tenant_scope() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_takes LIKE erp_stock_takes;
         INSERT INTO test_takes
            (id,owner_id,business_id,warehouse_id,status,started_at,completed_at,created_at)
         VALUES (1,7,71,11,'in_progress','2001-01-02 03:04:06',NULL,'2001-01-02 03:04:05'),
                (2,7,71,NULL,NULL,NULL,NULL,NULL),
                (3,8,72,13,'completed','2002-01-01','2002-01-02','2002-01-01');
         ALTER TABLE test_takes RENAME TO erp_stock_takes;
         CREATE TEMPORARY TABLE test_items LIKE erp_stock_take_items;
         INSERT INTO test_items (id,stock_take_id,product_id,expected_qty,counted_qty,variance,created_at)
         VALUES (1,1,21,1.125,1,-0.125,'2001-01-02 03:04:07'),
                (2,1,22,2,NULL,NULL,NULL),(3,3,23,1,1,0,'2002-01-01');
         ALTER TABLE test_items RENAME TO erp_stock_take_items;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(StockTakeService::new(
        Arc::new(SqlxStockTakeRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (user_id, is_owner, is_admin, view, business_id, page, expected) in [
        (7, true, false, false, 71, 1, "1"),
        (9, false, true, false, 71, 1, "1"),
        (10, false, false, true, 71, 1, "1"),
        (11, false, false, false, 71, 1, "denied"),
        (7, true, false, false, 71, 2, "2"),
        (8, true, false, false, 72, 1, "3"),
        (7, true, false, false, 71, 3, "empty"),
    ] {
        let user = AuthUser {
            user_id,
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
                        vec!["erp:inventory:view".into()]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let response = list_stock_takes(
            State(service.clone()),
            Extension(user),
            RawQuery(Some(format!("page={page}&page_size=1"))),
        )
        .await;
        if expected == "denied" {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            continue;
        }
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        if expected == "empty" {
            assert!(body.get("stock_takes").is_none());
            continue;
        }
        let rows = body["stock_takes"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row["id"], expected);
        if expected == "1" {
            assert_eq!(body["has_more"], true);
            assert_eq!(row["created_at"], "2001-01-02T03:04:05Z");
            assert_eq!(row["started_at"], "2001-01-02T03:04:06Z");
            assert!(row.get("completed_at").is_none());
            let items = row["items"].as_array().unwrap();
            assert_eq!(items.len(), 2);
            assert_eq!(items[0]["product_id"], "21");
            assert_eq!(items[0]["expected_qty"], 1.125);
            assert_eq!(items[0]["counted_qty"], 1.0);
            assert_eq!(items[0]["variance"], -0.125);
            assert_eq!(items[0]["created_at"], "2001-01-02T03:04:07Z");
            assert_eq!(items[1]["product_id"], "22");
            for field in ["counted_qty", "variance", "created_at"] {
                assert!(items[1].get(field).is_none());
            }
        } else if expected == "2" {
            assert!(row.get("items").is_none());
            assert_eq!(row["created_at"], "0001-01-01T00:00:00Z");
        } else {
            assert_eq!(row["completed_at"], "2002-01-02T00:00:00Z");
            assert_eq!(row["items"][0]["product_id"], "23");
        }
    }
}
