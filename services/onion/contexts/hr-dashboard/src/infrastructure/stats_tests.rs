use super::*;
use sqlx::mysql::MySqlPoolOptions;

const BUSINESS: i64 = 910_001;
const OTHER_BUSINESS: i64 = 910_002;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn pending_count_matches_the_business_leave_requests() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_leave LIKE hr_leave_requests; \
         ALTER TABLE test_leave RENAME TO hr_leave_requests; \
         CREATE TEMPORARY TABLE test_time_off LIKE hr_time_off_requests; \
         ALTER TABLE test_time_off RENAME TO hr_time_off_requests;",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (business_id, status) in [
        (BUSINESS, "pending"),
        (BUSINESS, "pending"),
        // Every write stores lowercase (LEAVE_STATUS_PENDING). This row counts
        // only because `status` uses the case insensitive utf8mb4_unicode_ci,
        // and it keeps the count right for rows written another way.
        (BUSINESS, "Pending"),
        (BUSINESS, "approved"),
        (BUSINESS, "rejected"),
        (BUSINESS, "canceled"),
        (OTHER_BUSINESS, "pending"),
    ] {
        sqlx::query(
            "INSERT INTO hr_leave_requests \
               (owner_id, business_id, employee_id, leave_type_id, start_date, end_date, \
                total_days, status) \
             VALUES (?, ?, 1, 1, '2026-12-28', '2026-12-29', 2, ?)",
        )
        .bind(business_id)
        .bind(business_id)
        .bind(status)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO hr_time_off_requests \
           (owner_id, business_id, staff_id, type, start_date, end_date, days_count, status) \
         VALUES (?, ?, 1, 'vacation', '2026-12-28', '2026-12-29', 2, 'pending')",
    )
    .bind(BUSINESS)
    .bind(BUSINESS)
    .execute(&pool)
    .await
    .unwrap();

    let repository = SqlxHrDashboardRepository::new(pool);
    assert_eq!(
        repository
            .load_stats(BUSINESS)
            .await
            .unwrap()
            .pending_time_off,
        3
    );
    assert_eq!(
        repository
            .load_stats(OTHER_BUSINESS)
            .await
            .unwrap()
            .pending_time_off,
        1
    );
}
