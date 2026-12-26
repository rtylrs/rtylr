use super::*;
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;

use crate::infrastructure::SqlxCoreRepository;
use axum::{
    extract::{RawQuery, State},
    Extension,
};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn hr_user(business_id: i64, owner: bool, admin: bool, view: bool) -> AuthUser {
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: owner,
            is_admin: admin,
            apps: vec![EffectiveAppAccess {
                app_id: APP_HR.into(),
                licensed: true,
                has_access: true,
                permissions: if view {
                    vec!["hr:employees:view".into()]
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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn employee_lists_scope_and_mask_historical_records() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TEMPORARY TABLE test_employees LIKE hr_employees;
        INSERT INTO test_employees (id,owner_id,business_id,first_name,last_name,email,salary,address,notes,created_at,updated_at)
        VALUES (1,7,71,'First','Example','a@example.test',123.45,'Private','Internal','2000-01-01','2001-01-01'),
               (2,7,72,'Second','Example','b@example.test',NULL,NULL,NULL,'2000-01-01','2001-01-01');
        ALTER TABLE test_employees RENAME TO hr_employees;
        CREATE TEMPORARY TABLE test_config LIKE hr_company_config;
        ALTER TABLE test_config RENAME TO hr_company_config;").execute(&pool).await.unwrap();
    let service = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (owner, admin, view) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        for business_id in [71, 72, 73] {
            let user = hr_user(business_id, owner, admin, view);
            let legacy = employees::list_employees(
                State(service.clone()),
                Extension(user.clone()),
                RawQuery(None),
            )
            .await;
            let v1 = employees::list_employees_v1(
                State(service.clone()),
                Extension(user),
                RawQuery(None),
            )
            .await;
            for (response, versioned) in [(legacy, false), (v1, true)] {
                if !owner && !admin && !view {
                    assert_eq!(response.status(), StatusCode::FORBIDDEN);
                    continue;
                }
                assert_eq!(response.status(), StatusCode::OK);
                let bytes = axum::body::to_bytes(response.into_body(), 65536)
                    .await
                    .unwrap();
                let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                if business_id == 73 {
                    if versioned {
                        assert!(body.get("employees").is_none());
                    } else {
                        assert_eq!(body["employees"], serde_json::json!([]));
                    }
                    continue;
                }
                let rows = body["employees"].as_array().unwrap();
                assert_eq!(rows.len(), 1);
                assert_eq!(body["total"], 1);
                let row = &rows[0];
                assert_eq!(row["id"], (business_id - 70).to_string());
                let sensitive = (owner || admin) && business_id == 71;
                if versioned {
                    assert_eq!(row["created_at"], "946684800");
                    assert_eq!(row["updated_at"], "978307200");
                    assert_eq!(row["monthly_salary"].as_f64(), sensitive.then_some(123.45));
                } else {
                    assert_eq!(row["created_at"], "2000-01-01T00:00:00Z");
                    if sensitive {
                        assert_eq!(row["salary"], 123.45);
                        assert_eq!(row["address"], "Private");
                        assert_eq!(row["notes"], "Internal");
                    } else {
                        for key in ["salary", "address", "notes"] {
                            assert!(row.get(key).is_none());
                        }
                    }
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn directory_lists_scope_historical_and_nullable_records() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_departments LIKE hr_departments;
         INSERT INTO test_departments (id,owner_id,business_id,name,created_at,updated_at)
         VALUES (1,7,71,'Sales','2000-01-01','2001-01-01'),
                (2,7,72,'Support',NULL,NULL);
         ALTER TABLE test_departments RENAME TO hr_departments;
         CREATE TEMPORARY TABLE test_locations LIKE hr_locations;
         INSERT INTO test_locations (id,owner_id,business_id,name,created_at,updated_at)
         VALUES (1,7,71,'East','2000-01-01','2001-01-01'),
                (2,7,72,'West','2000-01-01','2001-01-01');
         ALTER TABLE test_locations RENAME TO hr_locations;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    let anonymous = AuthUser {
        business_id: 71,
        ..Default::default()
    };
    let departments = organizations::list_core_departments(
        State(service.clone()),
        Extension(anonymous.clone()),
        RawQuery(None),
    )
    .await;
    let locations =
        organizations::list_locations(State(service.clone()), Extension(anonymous)).await;
    assert_eq!(departments.status(), StatusCode::FORBIDDEN);
    assert_eq!(locations.status(), StatusCode::FORBIDDEN);

    for (owner, admin, view) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        for business_id in [71, 72, 73] {
            let user = hr_user(business_id, owner, admin, view);
            let departments = organizations::list_core_departments(
                State(service.clone()),
                Extension(user.clone()),
                RawQuery(None),
            )
            .await;
            let locations =
                organizations::list_locations(State(service.clone()), Extension(user)).await;
            assert_eq!(
                (departments.status(), locations.status()),
                (StatusCode::OK, StatusCode::OK)
            );
            for (response, key) in [(departments, "departments"), (locations, "locations")] {
                let bytes = axum::body::to_bytes(response.into_body(), 65536)
                    .await
                    .unwrap();
                let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
                let rows = body[key].as_array().unwrap();
                if business_id == 73 {
                    assert!(rows.is_empty());
                    continue;
                }
                assert_eq!(rows.len(), 1);
                let row = &rows[0];
                if key == "departments" {
                    assert_eq!(row["id"], (business_id - 70).to_string());
                    assert_eq!(
                        row["created_at"],
                        if business_id == 71 {
                            "946684800"
                        } else {
                            "-62135596800"
                        }
                    );
                    assert_eq!(
                        row["updated_at"],
                        if business_id == 71 {
                            "978307200"
                        } else {
                            "-62135596800"
                        }
                    );
                } else {
                    assert_eq!(row["id"], business_id - 70);
                    assert_eq!(row["address"], "");
                    assert_eq!(row["created_at"], "2000-01-01T00:00:00Z");
                    assert_eq!(row["updated_at"], "2001-01-01T00:00:00Z");
                }
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn week_start_is_business_scoped_and_survives_unrelated_writes() {
    use crate::application::CoreRepository;
    use crate::domain::HrConfigRecord;

    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_config LIKE hr_company_config;
         ALTER TABLE test_config RENAME TO hr_company_config;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = SqlxCoreRepository::new(pool);
    let mut config = HrConfigRecord::default();
    let initial = repo.upsert_hr_config(71, &config).await.unwrap();
    assert_eq!(initial.work_week_start.as_deref(), Some("Monday"));
    config.work_week_start = Some("Sunday".into());
    repo.upsert_hr_config(71, &config).await.unwrap();
    config.work_week_start = None;
    config.directory_enabled = true;
    let updated = repo.upsert_hr_config(71, &config).await.unwrap();
    assert_eq!(updated.work_week_start.as_deref(), Some("Sunday"));
    let other = repo.upsert_hr_config(72, &config).await.unwrap();
    assert_eq!(other.work_week_start.as_deref(), Some("Monday"));
}
