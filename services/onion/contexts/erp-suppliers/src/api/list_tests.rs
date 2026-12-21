use super::*;
use crate::infrastructure::SqlxSupplierRepository;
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
async fn supplier_names_are_available_across_pages_only_within_the_permitted_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_suppliers LIKE erp_suppliers;
         INSERT INTO test_suppliers (id,owner_id,business_id,name,created_at,updated_at)
         VALUES (1,7,71,'Beans','2001-01-02 03:04:05','2001-01-03 04:05:06'),
                (2,7,71,'Milk',NULL,NULL),
                (3,7,72,'Coffee','2002-01-01',NULL);
         ALTER TABLE test_suppliers RENAME TO erp_suppliers;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(SupplierService::new(
        Arc::new(SqlxSupplierRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (is_owner, is_admin, view, business_id, page, expected) in [
        (true, false, false, 71, 1, Some(("1", "Beans"))),
        (false, true, false, 71, 1, Some(("1", "Beans"))),
        (false, false, true, 71, 2, Some(("2", "Milk"))),
        (false, false, true, 72, 1, Some(("3", "Coffee"))),
        (false, false, true, 72, 2, None),
        (false, false, false, 71, 1, None),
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
                        vec![VIEW_PERMISSION.into()]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let response = list_suppliers(
            State(service.clone()),
            Extension(user),
            RawQuery(Some(format!("page={page}&page_size=1"))),
        )
        .await;
        if !is_owner && !is_admin && !view {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
            continue;
        }
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            body["has_more"].as_bool().unwrap_or(false),
            business_id == 71 && page == 1
        );
        let Some((id, name)) = expected else {
            assert!(body.get("suppliers").is_none());
            continue;
        };
        let rows = body["suppliers"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], id);
        assert_eq!(rows[0]["name"], name);
        if id == "1" {
            assert_eq!(rows[0]["created_at"], "2001-01-02T03:04:05Z");
            assert_eq!(rows[0]["updated_at"], "2001-01-03T04:05:06Z");
        }
    }

    let beans = service.get_supplier_by_id(71, 1).await.unwrap();
    assert_eq!(beans.name, "Beans");
    assert_eq!(
        beans.created_at,
        Some("2001-01-02T03:04:05".parse().unwrap())
    );
    assert_eq!(
        beans.updated_at,
        Some("2001-01-03T04:05:06".parse().unwrap())
    );

    let milk = service.get_supplier_by_id(71, 2).await.unwrap();
    assert_eq!(milk.name, "Milk");
    assert_eq!(milk.created_at, None);
    assert_eq!(milk.updated_at, None);
    assert_eq!(
        service.get_supplier_by_id(71, 3).await.unwrap_err(),
        SUPPLIER_NOT_FOUND
    );
}
