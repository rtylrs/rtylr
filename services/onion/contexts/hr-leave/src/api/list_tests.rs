use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;

use crate::infrastructure::SqlxLeaveRepository;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn leave_types_scope_active_historical_records() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TEMPORARY TABLE test_types LIKE hr_leave_types;
        INSERT INTO test_types (owner_id,business_id,name,accrual_amount,is_active,created_at,updated_at)
        VALUES (7,71,'Annual',NULL,1,'2000-01-01','2001-01-01'),
               (7,71,'Inactive',NULL,0,'2000-01-01','2001-01-01'),
               (7,72,'Sick',NULL,1,'2000-01-01','2001-01-01');
        ALTER TABLE test_types RENAME TO hr_leave_types;").execute(&pool).await.unwrap();
    let service = Arc::new(LeaveService::new(
        Arc::new(SqlxLeaveRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (is_owner, is_admin, request) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        for (business_id, expected) in [(71, "Annual"), (72, "Sick"), (73, "")] {
            let user = AuthUser {
                user_id: 9,
                business_id,
                effective_access: Some(EffectiveAccess {
                    business_id,
                    is_owner,
                    is_admin,
                    apps: vec![EffectiveAppAccess {
                        app_id: APP_HR.into(),
                        licensed: true,
                        has_access: true,
                        permissions: if request {
                            vec!["hr:time_off:request".into()]
                        } else {
                            vec![]
                        },
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                ..Default::default()
            };
            let response = list_leave_types(State(service.clone()), Extension(user)).await;
            assert_eq!(response.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            if expected.is_empty() {
                assert!(body.get("leave_types").is_none());
                continue;
            }
            let rows = body["leave_types"].as_array().unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(body["total"], 1);
            assert_eq!(rows[0]["name"], expected);
            assert_eq!(rows[0]["created_at"], "946684800");
            assert_eq!(rows[0]["updated_at"], "978307200");
        }
    }
    let response = list_leave_types(State(service), Extension(AuthUser::default())).await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn leave_balances_scope_historical_records() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"
        CREATE TEMPORARY TABLE employees_test LIKE hr_employees;
        CREATE TEMPORARY TABLE balances_test LIKE hr_leave_balances;
        CREATE TEMPORARY TABLE roles_test LIKE hr_roles;
        CREATE TEMPORARY TABLE assignments_test LIKE hr_employee_roles;
        INSERT INTO employees_test (id,owner_id,business_id,user_id,first_name,last_name,email)
        VALUES (1,7,71,9,'A','One','a@example.test'),
               (2,7,71,10,'B','Two','b@example.test'),
               (3,7,72,NULL,'C','Three','c@example.test');
        INSERT INTO balances_test (owner_id,business_id,employee_id,leave_type_id,year,
                                   entitled_days,used_days,pending_days,created_at,updated_at)
        VALUES (7,71,1,11,2001,10,2,0.5,'2000-01-01','2001-01-01'),
               (7,71,2,12,2001,10,2,0.5,'2000-01-01','2001-01-01'),
               (7,72,3,13,2001,10,2,0.5,'2000-01-01','2001-01-01');
        INSERT INTO roles_test (id,owner_id,business_id,name,permissions)
        VALUES (1,7,71,'Approver','{"approve_time_off":true}');
        INSERT INTO assignments_test (owner_id,business_id,employee_id,role_id) VALUES (7,71,1,1);
        ALTER TABLE employees_test RENAME TO hr_employees;
        ALTER TABLE balances_test RENAME TO hr_leave_balances;
        ALTER TABLE roles_test RENAME TO hr_roles;
        ALTER TABLE assignments_test RENAME TO hr_employee_roles;
    "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(LeaveService::new(
        Arc::new(SqlxLeaveRepository::new(pool)),
        Arc::new(TestTenant),
    ));
    for (business_id, user_id, is_owner, is_admin, expected) in [
        (71, 7, true, false, vec!["A One", "B Two"]),
        (72, 7, true, false, vec!["C Three"]),
        (73, 7, true, false, vec![]),
        (71, 8, false, true, vec!["A One", "B Two"]),
        (71, 9, false, false, vec!["A One", "B Two"]),
        (71, 10, false, false, vec!["B Two"]),
    ] {
        let user = AuthUser {
            user_id,
            business_id,
            effective_access: Some(EffectiveAccess {
                business_id,
                is_owner,
                is_admin,
                apps: vec![EffectiveAppAccess {
                    app_id: APP_HR.into(),
                    licensed: true,
                    has_access: true,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let response = list_leave_balances(
            State(service.clone()),
            Extension(user),
            RawQuery(Some("year=2001".into())),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::OK,
            "user {user_id}, business {business_id}"
        );
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if expected.is_empty() {
            assert!(body.get("balances").is_none());
            assert!(body.get("total").is_none());
            continue;
        }
        let rows = body["balances"].as_array().unwrap();
        assert_eq!(body["total"], expected.len());
        assert_eq!(rows.len(), expected.len());
        for (row, name) in rows.iter().zip(expected) {
            assert_eq!(row["employee_name"], name);
            assert_eq!(row["remaining_days"], 7.5);
            assert_eq!(row["created_at"], "946684800");
            assert_eq!(row["updated_at"], "978307200");
        }
    }
}
