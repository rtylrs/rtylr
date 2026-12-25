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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_assigned_shift_reaches_the_staff_member_it_was_given_to() {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clear = "DELETE FROM hr_shift_assignments WHERE business_id IN (8881,8882);
        DELETE FROM hr_leave_requests WHERE business_id IN (8881,8882);
        DELETE FROM hr_staff_availability WHERE business_id IN (8881,8882);
        DELETE FROM hr_shifts WHERE business_id IN (8881,8882);
        DELETE FROM hr_staff WHERE business_id IN (8881,8882);
        DELETE FROM hr_employees WHERE business_id IN (8881,8882)";
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
    // Rana is staff 888101 and employee 888102. Sami is staff 888102 and employee 888101.
    // The highest id goes first: MySQL gives rows added by tests running at the same time
    // the next id after the highest, so 888101 first would let one of them take 888102.
    sqlx::raw_sql("INSERT INTO hr_employees (id,owner_id,business_id,user_id,first_name,last_name,email) VALUES
            (888201,8882,8882,88803,'Rana','B','rana@example.test'),(888102,8881,8881,88801,'Rana','B','rana@example.test'),
            (888101,8881,8881,88802,'Sami','A','sami@example.test');
        INSERT INTO hr_staff (id,owner_id,business_id,user_id,employee_id,first_name,last_name,email,role,start_date) VALUES
            (888201,8882,8882,88803,888201,'Rana','B','rana@example.test','staff','2026-01-01'),
            (888102,8881,8881,88802,NULL,'Sami','A','sami@example.test','staff','2026-01-01'),
            (888101,8881,8881,88801,888102,'Rana','B','rana@example.test','staff','2026-01-01');
        INSERT INTO hr_shifts (id,owner_id,business_id,name,start_time,end_time) VALUES
            (888201,8882,8882,'Night','18:00','23:00'),(888101,8881,8881,'Morning','09:00','17:00');
        INSERT INTO hr_leave_requests (owner_id,business_id,employee_id,leave_type_id,start_date,end_date,total_days,status) VALUES
            (8881,8881,888101,1,'2026-03-03','2026-03-03',1,'approved');
        INSERT INTO hr_staff_availability (owner_id,business_id,staff_id,specific_date,start_time,end_time,is_available) VALUES
            (8881,8881,888101,'2026-03-04','08:00','12:00',0)")
        .execute(&pool).await.unwrap();
    let service = ShiftService::new(
        Arc::new(SqlxShiftRepository::new(pool.clone())),
        Arc::new(Tenant),
    )
    .with_leave_checks(true);
    let assign = |business, staff, shift, date: &str| {
        service.create_shift_assignment(
            business,
            crate::domain::ShiftAssignmentRecord {
                employee_id: staff,
                shift_id: shift,
                date: date.into(),
                ..Default::default()
            },
        )
    };
    assign(8881, 888101, 888101, "2026-03-02").await.unwrap();
    assign(8882, 888201, 888201, "2026-03-02").await.unwrap();
    // Sami is on leave on the 3rd, Rana is not.
    assign(8881, 888101, 888101, "2026-03-03").await.unwrap();
    assert!(matches!(
        assign(8881, 888102, 888101, "2026-03-03").await,
        Err(ShiftError::RosterConflict)
    ));
    let (_, warnings) = assign(8881, 888101, 888101, "2026-03-04").await.unwrap();
    assert_eq!(warnings.len(), 1);
    let (_, warnings) = assign(8881, 888102, 888101, "2026-03-04").await.unwrap();
    assert!(warnings.is_empty());
    for business in [8881, 8882] {
        service
            .publish_roster(business, 0, "2026-03-02")
            .await
            .unwrap();
    }
    for (business, user, dates) in [
        (8881, 88801, vec!["2026-03-02", "2026-03-03", "2026-03-04"]),
        (8881, 88802, vec!["2026-03-04"]),
        (8882, 88803, vec!["2026-03-02"]),
        (8882, 88801, vec![]),
    ] {
        let (_, shifts) = service
            .get_my_schedule(business, user, "2026-03-02")
            .await
            .unwrap();
        let seen: Vec<_> = shifts.iter().map(|shift| shift.date.as_str()).collect();
        assert_eq!(seen, dates, "business {business}, user {user}");
    }
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn only_a_manager_of_the_business_overrides_an_outcome() {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clear = "DELETE FROM hr_shift_assignments WHERE business_id IN (8903,8904)";
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO hr_shift_assignments(id,owner_id,business_id,employee_id,shift_id,date,status,outcome_source)
        VALUES(890301,8903,8903,1,1,'2026-12-10','no_show','auto'),(890401,8904,8904,1,1,'2026-12-10','scheduled',NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = Arc::new(ShiftService::new(
        Arc::new(SqlxShiftRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    for (role, id, status, expected) in [
        ("member", "890301", "completed", StatusCode::FORBIDDEN),
        ("scheduler", "890301", "worked", StatusCode::BAD_REQUEST),
        ("scheduler", "x", "completed", StatusCode::BAD_REQUEST),
        ("scheduler", "890401", "completed", StatusCode::NOT_FOUND),
        ("scheduler", "890301", "completed", StatusCode::OK),
        // Saying it again is fine.
        ("owner", "890301", "completed", StatusCode::OK),
    ] {
        let response = set_assignment_outcome(
            State(service.clone()),
            Extension(caller(8903, role)),
            Path(id.into()),
            Request::new(serde_json::json!({ "status": status }).to_string().into()),
        )
        .await;
        assert_eq!(response.status(), expected, "{role} {id} {status}");
    }
    let saved = || async {
        sqlx::query_as::<_, (String, Option<String>, Option<i64>)>(
            "SELECT status,outcome_source,outcome_by FROM hr_shift_assignments WHERE business_id IN (8903,8904) ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    assert_eq!(
        saved().await,
        [
            ("completed".into(), Some("manager".into()), Some(42)),
            ("scheduled".into(), None, None)
        ]
    );
    // Back to scheduled lets the clock-in job decide again.
    service
        .set_assignment_outcome(8903, 890301, "scheduled", 42)
        .await
        .unwrap();
    assert_eq!(saved().await[0], ("scheduled".into(), None, Some(42)));
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_new_shift_replaces_a_cancelled_one_only() {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let clear = "DELETE FROM hr_shift_assignments WHERE business_id IN (8905,8906);
        DELETE FROM hr_shifts WHERE business_id IN (8905,8906)";
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO hr_shifts(id,owner_id,business_id,name,start_time,end_time) VALUES(890501,8905,8905,'Evening','14:00','22:00');
        INSERT INTO hr_shift_assignments(id,owner_id,business_id,employee_id,shift_id,date,status) VALUES
            (890501,8905,8905,1,890501,'2026-12-10','cancelled'),(890502,8905,8905,1,890501,'2026-12-11','completed'),
            (890601,8906,8906,1,890501,'2026-12-10','cancelled')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = ShiftService::new(
        Arc::new(SqlxShiftRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let assign = |date: &str| {
        let assignment = crate::domain::ShiftAssignmentRecord {
            employee_id: 1,
            shift_id: 890501,
            date: date.into(),
            ..Default::default()
        };
        service.create_shift_assignment(8905, assignment)
    };
    let (created, _) = assign("2026-12-10").await.unwrap();
    assert_eq!(created.status, "scheduled");
    assert!(matches!(
        assign("2026-12-11").await,
        Err(ShiftError::RosterConflict)
    ));
    let left: Vec<(i64, String)> = sqlx::query_as(
        "SELECT business_id,status FROM hr_shift_assignments WHERE business_id IN (8905,8906) ORDER BY business_id,date",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        left,
        [
            (8905, "scheduled".to_string()),
            (8905, "completed".into()),
            (8906, "cancelled".into())
        ]
    );
    sqlx::raw_sql(clear).execute(&pool).await.unwrap();
}

#[tokio::test]
async fn an_edited_shift_keeps_real_times() {
    let service = Arc::new(ShiftService::new(
        Arc::new(SqlxShiftRepository::new(
            sqlx::MySqlPool::connect_lazy("mysql://nobody@127.0.0.1:1/none").unwrap(),
        )),
        Arc::new(Tenant),
    ));
    for body in [
        serde_json::json!({"id": 1, "end_time": "24:00"}),
        serde_json::json!({"id": 1, "start_time": "9am"}),
    ] {
        let response = update_shift_legacy(
            State(service.clone()),
            Extension(caller(8905, "owner")),
            Request::new(body.to_string().into()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{body}");
    }
}
