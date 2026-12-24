use super::*;
use crate::infrastructure::SqlxCoreRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_HR};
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
async fn role_lists_scope_historical_records_and_require_manage_access() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_roles LIKE hr_roles;
         INSERT INTO test_roles
            (owner_id, business_id, name, description, permissions, is_system, created_at, updated_at)
         VALUES (7,71,'Manager',NULL,NULL,1,'2000-01-01','2001-01-01'),
                (7,72,'Staff','Team','[\"hr:employees:view\"]',0,'2000-01-01','2001-01-01');
         ALTER TABLE test_roles RENAME TO hr_roles;",
    ).execute(&pool).await.unwrap();
    let service = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (owner, admin, manage) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        for business_id in [71, 72, 73] {
            let user = AuthUser {
                user_id: if owner { 7 } else { 9 },
                business_id,
                effective_access: Some(EffectiveAccess {
                    business_id,
                    is_owner: owner,
                    is_admin: admin,
                    apps: vec![EffectiveAppAccess {
                        app_id: APP_HR.into(),
                        licensed: true,
                        has_access: true,
                        permissions: if manage {
                            vec!["hr:roles:manage".into()]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let response = list_roles(State(service.clone()), Extension(user)).await;
            if !owner && !admin && !manage {
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
                continue;
            }
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let roles = body["roles"].as_array().unwrap();
            if business_id == 73 {
                assert!(roles.is_empty());
                continue;
            }
            assert_eq!(roles.len(), 1);
            let role = &roles[0];
            assert_eq!(role["created_at"], "2000-01-01T00:00:00Z");
            assert_eq!(role["updated_at"], "2001-01-01T00:00:00Z");
            if business_id == 71 {
                assert_eq!(role["name"], "Manager");
                assert_eq!(role["description"], "");
                assert_eq!(role["permissions"], "");
                assert_eq!(role["is_system"], true);
            } else {
                assert_eq!(role["name"], "Staff");
                assert_eq!(role["description"], "Team");
                assert_eq!(role["permissions"], r#"["hr:employees:view"]"#);
                assert_eq!(role["is_system"], false);
            }
        }
    }
}
