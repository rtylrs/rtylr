use super::*;
use crate::infrastructure::SqlxTimeRepository;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_reminder_job_finds_each_employee_without_a_submitted_timesheet_once() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_entries LIKE hr_time_entries;
         INSERT INTO test_entries (owner_id,business_id,employee_id,date,duration_minutes)
         VALUES (7,71,3,'2001-01-07',10),(7,71,1,'2001-01-01',10),(7,71,1,'2001-01-02',10),
                (7,71,2,'2001-01-03',10),(7,71,4,'2001-01-08',10),(7,71,5,'2000-12-31',10),
                (7,72,6,'2001-01-03',10);
         ALTER TABLE test_entries RENAME TO hr_time_entries;
         CREATE TEMPORARY TABLE test_timesheets LIKE hr_timesheets;
         INSERT INTO test_timesheets (owner_id,business_id,employee_id,period_start,period_end,status)
         VALUES (7,71,2,'2001-01-01','2001-01-07','submitted'),
                (7,71,3,'2001-01-01','2001-01-07','draft'),
                (7,73,8,'2001-01-01','2001-01-07','draft');
         ALTER TABLE test_timesheets RENAME TO hr_timesheets;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxTimeRepository::new(pool.clone());

    // The job only logs a business it could not read, so its queries are checked directly too.
    run_unsubmitted_timesheet_reminder(&pool).await.unwrap();
    assert_eq!(
        repository.list_timesheet_business_ids().await.unwrap(),
        [71, 72, 73]
    );
    assert_eq!(
        repository
            .list_unsubmitted_employees(71, "2001-01-01", "2001-01-07")
            .await
            .unwrap(),
        [1, 3]
    );
}
