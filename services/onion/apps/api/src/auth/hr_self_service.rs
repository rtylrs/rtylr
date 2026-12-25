//! Attendance through the real sign-in check, with access saved the way the Team
//! screen saves it.

use super::*;
use axum::body::Body;
use axum::middleware::from_fn_with_state;
use onion_hr_attendance::application::AttendanceService;
use onion_hr_attendance::infrastructure::SqlxAttendanceRepository;
use onion_hr_core::application::CoreService;
use onion_hr_core::infrastructure::SqlxCoreRepository;
use onion_hub_admin::team::domain::AppRoleAssignmentInput;
use onion_hub_admin::team::TeamRepository;
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::tenant::TenantResolver;
use serde_json::Value;
use sqlx::mysql::MySqlPool;
use std::collections::HashMap;
use std::time::Duration;
use tower::ServiceExt;

struct BoundBusiness;

#[async_trait::async_trait]
impl TenantResolver for BoundBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

/// A signed-in person with an employee record and one closed day on file.
async fn person(pool: &MySqlPool, business: i64, name: &str) -> (i64, i64) {
    let email = format!("{name}-{business}@example.invalid");
    let user = insert(
        pool,
        format!(
            "INSERT INTO users (email, password_hash, full_name, business_id) \
             VALUES ('{email}', '', '{name}', {business})"
        ),
    )
    .await;
    insert(
        pool,
        format!(
            "INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified) \
             VALUES ({user}, {business}, 'direct_credentials', 'active', TRUE)"
        ),
    )
    .await;
    let employee = insert(
        pool,
        format!(
            "INSERT INTO hr_employees (owner_id, business_id, user_id, first_name, last_name, email, status) \
             VALUES ({business}, {business}, {user}, '{name}', 'Test', '{email}', 'active')"
        ),
    )
    .await;
    insert(
        pool,
        format!(
            "INSERT INTO hr_attendance_records \
               (owner_id, business_id, employee_id, date, clock_in_at, clock_out_at, duration_minutes) \
             VALUES ({business}, {business}, {employee}, '2001-01-02', \
                     '2001-01-02 08:00:00', '2001-01-02 09:00:00', 60)"
        ),
    )
    .await;
    (user, employee)
}

async fn business(pool: &MySqlPool) -> (i64, i64, i64) {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let business = insert(
        pool,
        format!("INSERT INTO businesses (name, owner_id) VALUES ('HR self-service {stamp}', 0)"),
    )
    .await;
    let (owner, employee) = person(pool, business, "owner").await;
    sqlx::query("UPDATE businesses SET owner_id = ? WHERE id = ?")
        .bind(owner)
        .bind(business)
        .execute(pool)
        .await
        .unwrap();
    (business, owner, employee)
}

/// Ids cross the wire as numbers or as int64 strings.
fn id(value: &Value) -> i64 {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .unwrap_or_else(|| panic!("not an id: {value}"))
}

async fn system_role(pool: &MySqlPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = ?")
        .bind(key)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn employees_given_hr_reach_only_their_own_attendance() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let team = TeamRepository::new(pool.clone());
    let manager_role = system_role(&pool, "hr.manager").await;
    let sales_role = system_role(&pool, "crm.manager").await;
    let (first, first_owner, first_owner_employee) = business(&pool).await;
    let (second, _, _) = business(&pool).await;

    // name -> (business, user, employee)
    let mut people: HashMap<&str, (i64, i64, i64)> =
        HashMap::from([("owner", (first, first_owner, first_owner_employee))]);
    for (name, home, member_type, apps, profiles) in [
        ("admin", first, "admin", vec![], vec![]),
        (
            "manager",
            first,
            "member",
            vec!["hr"],
            vec![("hr", manager_role)],
        ),
        ("employee", first, "member", vec!["hr"], vec![]),
        (
            "sales",
            first,
            "member",
            vec!["crm"],
            vec![("crm", sales_role)],
        ),
        ("elsewhere", second, "member", vec!["hr"], vec![]),
    ] {
        let (user, employee) = person(&pool, home, name).await;
        let apps: Vec<String> = apps.into_iter().map(String::from).collect();
        let profiles: Vec<AppRoleAssignmentInput> = profiles
            .into_iter()
            .map(|(app, role)| AppRoleAssignmentInput {
                app_id: app.into(),
                role_ids: vec![role],
                source: "explicit".into(),
                status: "active".into(),
                ..Default::default()
            })
            .collect();
        let owner: i64 = sqlx::query_scalar("SELECT owner_id FROM businesses WHERE id = ?")
            .bind(home)
            .fetch_one(&pool)
            .await
            .unwrap();
        team.upsert_normalized_authorization(
            home,
            owner,
            user,
            &apps,
            member_type,
            "active",
            &profiles,
            &[],
        )
        .await
        .unwrap();
        people.insert(name, (home, user, employee));
    }

    let identity = Arc::new(IdentityService::new(
        IdentityRepository::new(pool.clone()),
        String::new(),
        Duration::ZERO,
    ));
    let tenant = Arc::new(BoundBusiness);
    let core = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool.clone())),
        tenant.clone(),
    ));
    let attendance = onion_hr_attendance::api::router(Arc::new(AttendanceService::new(
        Arc::new(SqlxAttendanceRepository::new(pool.clone())),
        tenant,
        Some(core),
    )))
    .layer(from_fn_with_state(identity.clone(), auth_middleware));

    let call = |name: &str, method: Method, uri: String| {
        let (business, user, _) = people[name];
        let (identity, attendance) = (identity.clone(), attendance.clone());
        async move {
            let token = identity.generate_token(user).await.unwrap();
            let body = if method == Method::POST {
                Body::from(r#"{"method":"app"}"#)
            } else {
                Body::empty()
            };
            let response = attendance
                .oneshot(
                    Request::builder()
                        .method(method)
                        .uri(uri)
                        .header(header::AUTHORIZATION, format!("Bearer {token}"))
                        .header("X-Business-Id", business.to_string())
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(body)
                        .unwrap(),
                )
                .await
                .unwrap();
            let status = response.status();
            let bytes = axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap();
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            )
        }
    };
    let employee_ids = |body: &Value| -> Vec<i64> {
        body["records"]
            .as_array()
            .unwrap()
            .iter()
            .map(|record| id(&record["employee_id"]))
            .collect()
    };

    for name in ["owner", "admin", "manager", "employee", "elsewhere"] {
        let own = people[name].2;
        for uri in [
            "/hr/attendance/v1/attendance".to_string(),
            format!(
                "/hr/attendance/v1/attendance?employee_id={}",
                people["manager"].2
            ),
            "/hr/attendance".to_string(),
        ] {
            let (status, body) = call(name, Method::GET, uri.clone()).await;
            assert_eq!(status, StatusCode::OK, "{name} {uri}: {body}");
            assert_eq!(employee_ids(&body), [own], "{name} {uri}");
        }
    }

    // Nobody but the manager may ask for the manager's days by id on the older route.
    let (status, _) = call(
        "employee",
        Method::GET,
        format!("/hr/attendance?employee_id={}", people["manager"].2),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = call(
        "employee",
        Method::POST,
        "/hr/attendance/v1/attendance/clock-in".into(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(id(&body["record"]["employee_id"]), people["employee"].2);

    // Someone without HR is refused, even with an employee record.
    for (method, uri) in [
        (Method::GET, "/hr/attendance/v1/attendance"),
        (Method::GET, "/hr/attendance"),
        (Method::POST, "/hr/attendance/v1/attendance/clock-in"),
    ] {
        let (status, _) = call("sales", method, uri.into()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "sales {uri}");
    }

    // An employee of one business cannot read the other through its id.
    let (_, user, _) = people["employee"];
    let token = identity.generate_token(user).await.unwrap();
    let response = attendance
        .clone()
        .oneshot(
            Request::builder()
                .uri("/hr/attendance/v1/attendance")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header("X-Business-Id", second.to_string())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_ne!(response.status(), StatusCode::OK);
}
