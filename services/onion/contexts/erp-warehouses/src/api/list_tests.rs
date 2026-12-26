use super::*;
use crate::infrastructure::SqlxWarehouseRepository;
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
async fn new_transfer_loads_warehouses_with_nullable_and_populated_timestamps() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_warehouses LIKE erp_warehouses;
         INSERT INTO test_warehouses
            (id,owner_id,business_id,name,capacity,created_at,updated_at)
         VALUES (11,7,71,'Central',100,'2026-01-02 03:04:05','2026-02-03 04:05:06'),
                (12,7,71,'Depot',NULL,NULL,NULL),
                (13,7,72,'Other business',50,NULL,NULL);
         ALTER TABLE test_warehouses RENAME TO erp_warehouses;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(WarehouseService::new(
        Arc::new(SqlxWarehouseRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (is_owner, is_admin, permission, business_id) in [
        (true, false, None, 71),
        (false, true, None, 71),
        (false, false, Some("erp:inventory:transfer"), 71),
        (false, false, Some("erp:inventory:view"), 71),
        (false, false, Some("erp:inventory:transfer"), 73),
        (false, false, None, 71),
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
                    permissions: permission.into_iter().map(String::from).collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let response = list_warehouses(
            State(service.clone()),
            Extension(user),
            RawQuery(Some("limit=100&offset=0".into())),
        )
        .await;
        if !is_owner && !is_admin && permission.is_none() {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            continue;
        }
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if business_id == 73 {
            assert!(body.get("warehouses").is_none());
            continue;
        }
        let rows = body["warehouses"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], "11");
        assert_eq!(rows[0]["name"], "Central");
        assert_eq!(rows[0]["created_at"], "2026-01-02T03:04:05Z");
        assert_eq!(rows[0]["updated_at"], "2026-02-03T04:05:06Z");
        assert_eq!(rows[1]["id"], "12");
        assert_eq!(rows[1]["name"], "Depot");
        assert_eq!(rows[1]["capacity"], "0");
        assert_eq!(rows[1]["created_at"], "0001-01-01T00:00:00Z");
        assert_eq!(rows[1]["updated_at"], "0001-01-01T00:00:00Z");
    }
}
