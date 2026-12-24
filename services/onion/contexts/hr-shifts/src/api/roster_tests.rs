use super::*;
use crate::infrastructure::SqlxShiftRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::{MySqlConnectOptions, MySqlPoolOptions};

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

fn caller(business_id: i64, role: &str) -> AuthUser {
    AuthUser {
        user_id: 42,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: role == "owner",
            is_admin: role == "admin",
            apps: vec![EffectiveAppAccess {
                app_id: APP_HR.into(),
                licensed: true,
                has_access: true,
                permissions: if role == "scheduler" {
                    vec!["hr:schedules:manage".into()]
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

async fn roster(pool: &sqlx::MySqlPool, user: AuthUser, query: Option<&str>) -> Response {
    let service = ShiftService::new(
        Arc::new(SqlxShiftRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    get_roster_legacy(
        State(Arc::new(service)),
        Extension(user),
        RawQuery(query.map(str::to_owned)),
    )
    .await
}

#[tokio::test]
async fn invalid_roster_weeks_are_client_errors_after_authorization() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(MySqlConnectOptions::new());
    for query in [
        None,
        Some("week_start="),
        Some("week_start=2026-02-29"),
        Some("week_start=0999-12-31"),
        Some("week_start=9999-12-31"),
    ] {
        for role in ["owner", "admin", "scheduler"] {
            assert_eq!(
                roster(&pool, caller(1, role), query).await.status(),
                StatusCode::BAD_REQUEST
            );
        }
        assert_eq!(
            roster(&pool, caller(1, "member"), query).await.status(),
            StatusCode::FORBIDDEN
        );
    }
}

#[tokio::test]
async fn roster_repository_failures_stay_generic() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(MySqlConnectOptions::new());
    pool.close().await;
    let response = roster(&pool, caller(1, "owner"), Some("week_start=2020-01-06")).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let bytes = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),
        serde_json::json!({"message": "Failed to get roster"})
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn roster_reads_only_the_requested_business_and_week() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let mut connection = pool.acquire().await.unwrap();
    sqlx::query("CREATE TEMPORARY TABLE hr_shift_assignments AS SELECT * FROM hr_shift_assignments AS source WHERE FALSE")
        .execute(&mut *connection)
        .await
        .unwrap();
    sqlx::query("INSERT INTO hr_shift_assignments (id, owner_id, business_id, employee_id, shift_id, date, created_at, updated_at)
        VALUES (1,1,1,11,1,'2020-01-06','2019-12-20','2019-12-20'),
               (2,2,2,22,2,'2020-01-12','2019-12-20','2019-12-20'),
               (3,1,1,33,3,'2020-01-13','2019-12-20','2019-12-20')")
        .execute(&mut *connection).await.unwrap();
    drop(connection);
    let query = Some("week_start=2020-01-06");
    for (business, role, expected) in [
        (1, "owner", Some("11")),
        (2, "admin", Some("22")),
        (1, "scheduler", Some("11")),
        (3, "owner", None),
    ] {
        let response = roster(&pool, caller(business, role), query).await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let assignments = body["assignments"].as_array().unwrap();
        assert_eq!(assignments.len(), usize::from(expected.is_some()));
        if let Some(employee) = expected {
            assert_eq!(assignments[0]["employee_id"], employee);
        }
    }
    assert_eq!(
        roster(&pool, caller(1, "member"), query).await.status(),
        StatusCode::FORBIDDEN
    );
}
