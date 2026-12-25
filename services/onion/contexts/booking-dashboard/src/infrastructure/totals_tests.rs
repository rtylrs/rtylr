use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn totals_split_today_upcoming_and_the_month() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in ["booking_appointments", "booking_services"] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO booking_services (id,owner_id,business_id,name,price) VALUES \
           (1,71,71,'Cut',10.25),(2,71,71,'Colour',40.50); \
         INSERT INTO booking_appointments \
           (owner_id,business_id,service_id,start_time,end_time,status) VALUES \
           (71,71,1,'2001-04-30 23:59:59','2001-05-01 00:30:00','completed'), \
           (71,71,1,'2001-05-01 00:00:00','2001-05-01 00:30:00','completed'), \
           (71,71,2,'2001-05-02 09:00:00','2001-05-02 09:30:00','cancelled'), \
           (71,71,NULL,'2001-05-10 00:00:00','2001-05-10 00:30:00','confirmed'), \
           (71,71,2,'2001-05-10 23:59:59','2001-05-11 00:30:00','pending'), \
           (71,71,2,'2001-05-11 00:00:00','2001-05-11 00:30:00','confirmed'), \
           (71,71,1,'2001-06-20 09:00:00','2001-06-20 09:30:00','pending'), \
           (71,71,1,'2001-06-21 09:00:00','2001-06-21 09:30:00','no_show'), \
           (72,72,1,'2001-05-10 09:00:00','2001-05-10 09:30:00','confirmed')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxBookingDashboardRepository::new(pool);
    let midnight = |month, day| {
        chrono::NaiveDate::from_ymd_opt(2001, month, day)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    };
    let totals = repository
        .totals(71, midnight(5, 1), midnight(5, 10), midnight(5, 11))
        .await
        .unwrap();
    assert_eq!(
        totals,
        DashboardTotals {
            today: 2,
            upcoming: 2,
            month: 7,
            month_cancelled: 1,
            month_revenue: 50.75,
        }
    );
    let empty = repository
        .totals(73, midnight(5, 1), midnight(5, 10), midnight(5, 11))
        .await
        .unwrap();
    assert_eq!(empty, DashboardTotals::default());
}
