use super::*;
use crate::infrastructure::SqlxAttendanceRepository;
use onion_hr_core::{application::CoreService, infrastructure::SqlxCoreRepository};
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

async fn history(response: Response) -> ListAttendanceResponse {
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn attendance_reads_closed_and_active_records_for_the_signed_in_employee() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_employees LIKE hr_employees;
         INSERT INTO test_employees (id,owner_id,business_id,user_id,first_name,last_name,email)
         VALUES (1,7,71,7,'Alex','One','one@example.test'),
                (2,8,72,8,'Sam','Two','two@example.test'),
                (3,7,71,9,'Lee','Three','three@example.test'),
                (4,7,71,10,'Pat','Four','four@example.test'),
                (5,7,71,11,'Kim','Five','five@example.test');
         ALTER TABLE test_employees RENAME TO hr_employees;
         CREATE TEMPORARY TABLE test_records LIKE hr_attendance_records;
         INSERT INTO test_records (owner_id,business_id,employee_id,date,clock_in_at,clock_out_at,
                                   duration_minutes,created_at,updated_at)
         SELECT owner_id,business_id,id,'2001-01-02','2001-01-02 08:00:00','2001-01-02 09:00:00',
                60,'2001-01-02 08:00:00','2001-01-02 09:00:00' FROM hr_employees LIMIT 5;
         INSERT INTO test_records (owner_id,business_id,employee_id,date,clock_in_at)
         VALUES (7,71,1,'2001-01-03','2001-01-03 08:00:00'),
                (8,72,1,'2001-01-04','2001-01-04 08:00:00');
         ALTER TABLE test_records RENAME TO hr_attendance_records;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let tenant = Arc::new(TestTenant);
    let core = Arc::new(CoreService::new(
        Arc::new(SqlxCoreRepository::new(pool.clone())),
        tenant.clone(),
    ));
    let service = Arc::new(AttendanceService::new(
        Arc::new(SqlxAttendanceRepository::new(pool)),
        tenant,
        Some(core),
    ));
    let active = service.get_active_clock_in(71, 1).await.unwrap().unwrap();
    assert_eq!(active.date, "2001-01-03");
    assert!(service.get_active_clock_in(72, 2).await.unwrap().is_none());

    for (business_id, user_id, employee_id) in
        [(71, 7, 1), (72, 8, 2), (71, 9, 3), (71, 10, 4), (71, 11, 5)]
    {
        let user = AuthUser {
            user_id,
            business_id,
            effective_access: Some(EffectiveAccess {
                business_id,
                is_owner: matches!(user_id, 7 | 8),
                is_admin: user_id == 9,
                apps: vec![EffectiveAppAccess {
                    app_id: APP_HR.into(),
                    licensed: true,
                    has_access: true,
                    permissions: if user_id == 10 {
                        vec!["hr:employees:view".into()]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        let state = State(service.clone());
        let caller = Extension(user);
        let legacy = get_attendance_legacy(state.clone(), caller.clone(), RawQuery(None)).await;
        let versioned = list_attendance(
            state.clone(),
            caller.clone(),
            RawQuery(Some("employee_id=999".into())),
        )
        .await;
        for response in [legacy, versioned] {
            let page = history(response).await;
            let expected = if employee_id == 1 { 2 } else { 1 };
            assert_eq!(page.total, expected);
            assert_eq!(page.records.len() as i64, expected);
            assert!(page.records.iter().all(|r| r.employee_id == employee_id));
            let closed = page.records.last().unwrap();
            assert_eq!(closed.clock_in_at, 978_422_400);
            assert_eq!(closed.clock_out_at, Some(978_426_000));
            assert_eq!(closed.created_at, closed.clock_in_at);
            assert_eq!(Some(closed.updated_at), closed.clock_out_at);
            assert_eq!(closed.duration_minutes, Some(60));
            if employee_id == 1 {
                let active = &page.records[0];
                assert_eq!(active.date, "2001-01-03");
                assert_eq!(active.clock_out_at, None);
                assert_eq!(active.duration_minutes, None);
                assert_eq!(active.clock_in_lat, None);
            }
        }
        let denied = get_attendance_legacy(
            state.clone(),
            caller.clone(),
            RawQuery(Some("employee_id=999".into())),
        )
        .await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        let empty =
            history(list_attendance(state, caller, RawQuery(Some("date=2001-01-01".into()))).await)
                .await;
        assert!(empty.records.is_empty());
        assert_eq!(empty.total, 0);
    }
}
