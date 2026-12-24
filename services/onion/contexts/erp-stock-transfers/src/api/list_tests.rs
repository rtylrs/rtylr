use super::*;
use crate::infrastructure::SqlxStockTransferRepository;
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
async fn transfer_history_preserves_timestamps_permissions_and_tenant_scope() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_transfers LIKE erp_stock_transfers;
         INSERT INTO test_transfers
            (id,owner_id,business_id,from_warehouse_id,to_warehouse_id,status,created_at,updated_at)
         VALUES (1,7,71,11,12,'received','2001-01-02 03:04:05','2001-01-03 04:05:06'),
                (2,7,71,12,11,NULL,NULL,NULL),
                (3,7,72,13,14,'draft','2002-01-01',NULL);
         ALTER TABLE test_transfers RENAME TO erp_stock_transfers;
         CREATE TEMPORARY TABLE test_items LIKE erp_stock_transfer_items;
         INSERT INTO test_items (transfer_id,product_id,quantity,created_at)
         VALUES (1,21,1.125,'2001-01-02 03:04:06'),(3,22,2,NULL);
         ALTER TABLE test_items RENAME TO erp_stock_transfer_items;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(StockTransferService::new(
        Arc::new(SqlxStockTransferRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (is_owner, is_admin, view, business_id, page, expected) in [
        (true, false, false, 71, 1, "1"),
        (false, true, false, 71, 1, "1"),
        (false, false, true, 71, 1, "1"),
        (false, false, false, 71, 1, "denied"),
        (true, false, false, 71, 2, "2"),
        (true, false, false, 72, 1, "3"),
        (true, false, false, 73, 1, "empty"),
    ] {
        let user = AuthUser {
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
        let response = list_stock_transfers(
            State(service.clone()),
            Extension(user),
            RawQuery(Some(format!("page={page}&page_size=1"))),
        )
        .await;
        if expected == "denied" {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            continue;
        }
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if expected == "empty" {
            assert!(body.get("stock_transfers").is_none());
            continue;
        }
        let rows = body["stock_transfers"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!(row["id"], expected);
        if expected == "1" {
            assert_eq!(body["has_more"], true);
            assert_eq!(row["created_at"], "2001-01-02T03:04:05Z");
            assert_eq!(row["updated_at"], "2001-01-03T04:05:06Z");
            assert_eq!(row["items"][0]["quantity"], 1.125);
            assert_eq!(row["items"][0]["created_at"], "2001-01-02T03:04:06Z");
        }
    }
    let detail = service.get_by_id(71, 1).await.unwrap();
    assert_eq!(detail.items[0].product_id, 21);
    let missing_times = service.get_by_id(71, 2).await.unwrap();
    assert!(missing_times.created_at.is_none() && missing_times.updated_at.is_none());
    assert_eq!(
        service.get_by_id(72, 1).await.unwrap_err(),
        STOCK_TRANSFER_NOT_FOUND
    );
}
