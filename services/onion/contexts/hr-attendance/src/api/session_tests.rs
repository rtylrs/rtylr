use super::*;
use crate::application::AttendanceRepository;
use crate::domain::{AttendanceRecord, CLOCK_IN_METHOD_APP};
use crate::infrastructure::SqlxAttendanceRepository;
use onion_platform::tenant::TenantResolver;
use sqlx::mysql::MySqlPoolOptions;
use sqlx::MySqlPool;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

/// (ended_at equals the record's clock out, duration_minutes) of one break.
async fn break_state(pool: &MySqlPool, id: i64, record_id: i64) -> (Option<i64>, Option<i64>) {
    sqlx::query_as(
        "SELECT CAST(b.ended_at = r.clock_out_at AS SIGNED), \
                CAST(b.duration_minutes AS SIGNED) \
         FROM hr_breaks b, hr_attendance_records r WHERE b.id = ? AND r.id = ?",
    )
    .bind(id)
    .bind(record_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

// T-1238 and T-1322: clocking out ended no break, so a break left open ran on
// for days. Now clocking out ends the breaks of that session, and only those.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn clocking_out_ends_the_breaks_of_that_session_only() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_records LIKE hr_attendance_records;
         ALTER TABLE test_records RENAME TO hr_attendance_records;
         CREATE TEMPORARY TABLE test_breaks LIKE hr_breaks;
         ALTER TABLE test_breaks RENAME TO hr_breaks;
         CREATE TEMPORARY TABLE test_config LIKE hr_attendance_config;
         ALTER TABLE test_config RENAME TO hr_attendance_config;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let service = AttendanceService::new(
        Arc::new(SqlxAttendanceRepository::new(pool.clone())),
        Arc::new(TestTenant),
        None,
    );
    let clock_in = |employee_id| AttendanceRecord {
        employee_id,
        clock_in_method: CLOCK_IN_METHOD_APP.into(),
        ..Default::default()
    };
    let record = service.clock_in(81, clock_in(1)).await.unwrap();
    assert_eq!(
        service.clock_in(81, clock_in(1)).await.unwrap_err(),
        AttendanceError::AlreadyClockedIn
    );

    // 1: open, started the second the shift began. 2: open, left from a shift
    // two days ago. 3: someone else's. 4: another business. 5: already ended.
    sqlx::query("SET @start = (SELECT clock_in_at FROM hr_attendance_records WHERE id = ?)")
        .bind(record.id)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO hr_breaks (id, owner_id, business_id, employee_id, staff_name, started_at,
                                ended_at, duration_minutes)
         VALUES (1, 81, 81, 1, 'Jad', @start, NULL, NULL),
                (2, 81, 81, 1, 'Jad', @start - INTERVAL 2 DAY, NULL, NULL),
                (3, 81, 81, 2, 'Omar', @start, NULL, NULL),
                (4, 82, 82, 1, 'Jad', @start, NULL, NULL),
                (5, 81, 81, 1, 'Jad', @start, @start + INTERVAL 5 MINUTE, 5);",
    )
    .execute(&pool)
    .await
    .unwrap();

    let closed = service.clock_out(81, 1, record.id).await.unwrap();
    assert_eq!(closed.id, record.id);
    assert!(closed.clock_out_at.is_some());
    assert_eq!(break_state(&pool, 1, record.id).await, (Some(1), Some(0)));
    for untouched in [2, 3, 4] {
        assert_eq!(break_state(&pool, untouched, record.id).await, (None, None));
    }
    assert_eq!(break_state(&pool, 5, record.id).await, (Some(0), Some(5)));

    // A second clock out of the same record changes nothing, and ends no
    // break started since.
    sqlx::query(
        "INSERT INTO hr_breaks (id, owner_id, business_id, employee_id, staff_name, started_at)
         VALUES (6, 81, 81, 1, 'Jad', NOW())",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        service.clock_out(81, 1, record.id).await.unwrap_err(),
        AttendanceError::NotClockedIn
    );
    let repository = SqlxAttendanceRepository::new(pool.clone());
    let mut again = closed.clone();
    again.clock_out_at = Some(chrono::Utc::now().naive_utc() + chrono::Duration::hours(3));
    assert_eq!(
        repository
            .update_attendance_record(81, again)
            .await
            .unwrap_err(),
        AttendanceError::NotClockedIn
    );
    assert_eq!(break_state(&pool, 6, record.id).await, (None, None));
    let unchanged: i64 = sqlx::query_scalar(
        "SELECT CAST(clock_out_at = ? AS SIGNED) FROM hr_attendance_records WHERE id = ?",
    )
    .bind(closed.clock_out_at)
    .bind(record.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unchanged, 1);

    // A clock in reads back its own row, so the next shift starts clean.
    let next = service.clock_in(81, clock_in(1)).await.unwrap();
    assert_ne!(next.id, record.id);
    assert!(next.clock_out_at.is_none());

    // A stale tab retrying the previous shift must not close the new one.
    assert_eq!(
        service.clock_out(81, 1, record.id).await.unwrap_err(),
        AttendanceError::NotClockedIn
    );
    assert_eq!(break_state(&pool, 6, record.id).await, (None, None));
    let active = service.get_active_clock_in(81, 1).await.unwrap().unwrap();
    assert_eq!(active.id, next.id);
    assert!(active.clock_out_at.is_none());
    let finished = service.clock_out(81, 1, next.id).await.unwrap();
    assert_eq!(finished.id, next.id);
    assert!(finished.clock_out_at.is_some());

    // The Portal finds the shift blocking clock-in on the first history page.
    let old = sqlx::query(
        "INSERT INTO hr_attendance_records (owner_id,business_id,employee_id,date,clock_in_at)
         VALUES (81,81,1,CURRENT_DATE - INTERVAL 5 DAY,NOW() - INTERVAL 5 DAY)",
    )
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id() as i64;
    assert_eq!(
        service.clock_in(81, clock_in(1)).await.unwrap_err(),
        AttendanceError::AlreadyClockedIn
    );
    let page = |offset| crate::domain::ListAttendanceParams {
        employee_id: 1,
        date_from: MINIMUM_ATTENDANCE_DATE.parse().unwrap(),
        date_to: MAXIMUM_ATTENDANCE_DATE.parse().unwrap(),
        limit: 1,
        offset,
    };
    let (first, total) = service.get_my_attendance(81, 1, page(0)).await.unwrap();
    assert_eq!(total, 3);
    assert_eq!(first[0].id, old);
    let (second, _) = service.get_my_attendance(81, 1, page(1)).await.unwrap();
    assert_eq!(second[0].id, next.id);
}
