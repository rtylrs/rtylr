use super::*;
use crate::infrastructure::SqlxOvertimeRepository;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn detection_flags_each_employee_over_the_threshold_once() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    // MySQL cannot open a temporary table twice in one statement, so this uses the
    // real table under a business of its own.
    let business: i64 = sqlx::query_scalar("SELECT CAST(UUID_SHORT() >> 8 AS SIGNED)")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TEMPORARY TABLE test_entries LIKE hr_time_entries;
         INSERT INTO test_entries (owner_id,business_id,employee_id,date,duration_minutes,status)
         VALUES (7,{business},1,'2001-01-02',300,'approved'),(7,{business},1,'2001-01-02',240,'submitted'),
                (7,{business},2,'2001-01-02',480,'approved'),(7,{business},3,'2001-01-02',600,'draft'),
                (7,{business},4,'2001-01-02',500,'approved'),(7,{business},5,'2001-01-02',510,'approved'),
                (7,{business},6,'2001-01-03',900,'approved'),(7,{business}+1,7,'2001-01-02',900,'approved');
         ALTER TABLE test_entries RENAME TO hr_time_entries;
         CREATE TEMPORARY TABLE test_config LIKE hr_overtime_config;
         INSERT INTO test_config (owner_id,business_id,daily_threshold_minutes,default_multiplier,auto_detect_enabled)
         VALUES (7,{business},480,1.5,TRUE);
         ALTER TABLE test_config RENAME TO hr_overtime_config;
         INSERT INTO hr_overtime_requests (owner_id,business_id,employee_id,date,planned_extra_minutes,status)
         VALUES (7,{business},4,'2001-01-02',5,'pending'),(7,{business},5,'2001-01-02',5,'rejected');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxOvertimeRepository::new(pool.clone());
    let mut detected = Vec::new();
    for _ in 0..2 {
        detected.push(
            OvertimeService::detect_and_flag_overtime(&repository, business, "2001-01-02").await,
        );
    }
    // Employee 4 already has a request, which the insert itself must also respect.
    let candidates: Vec<OvertimeDetectionCandidate> = [4, 8]
        .map(|employee_id| OvertimeDetectionCandidate {
            employee_id,
            extra_minutes: 9,
            ..Default::default()
        })
        .into();
    let direct = repository
        .create_flagged_overtime_requests(business, "2001-01-02", &candidates)
        .await;
    let listed = repository
        .list_overtime_requests(
            business,
            &ListOvertimeRequestsParams {
                limit: 20,
                ..Default::default()
            },
        )
        .await;
    sqlx::query("DELETE FROM hr_overtime_requests WHERE business_id = ?")
        .bind(business)
        .execute(&pool)
        .await
        .unwrap();

    for result in detected {
        result.unwrap();
    }
    direct.unwrap();
    let (mut requests, total) = listed.unwrap();
    assert_eq!(total, 5);
    requests.sort_by_key(|request| request.id);
    assert!(requests.iter().all(|request| request.created_at.is_some()));
    assert_eq!(
        requests
            .iter()
            .map(|request| (
                request.employee_id,
                request.planned_extra_minutes,
                request.status.as_str(),
                request.reason.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (4, 5, "pending", ""),
            (5, 5, "rejected", ""),
            (1, 60, "flagged", "auto-detected overtime"),
            (5, 30, "flagged", "auto-detected overtime"),
            (8, 9, "flagged", "auto-detected overtime"),
        ]
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_daily_job_flags_only_yesterday_for_businesses_that_opted_in() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let business: i64 = sqlx::query_scalar("SELECT CAST(UUID_SHORT() >> 8 AS SIGNED)")
        .fetch_one(&pool)
        .await
        .unwrap();
    let (second, opted_out) = (business + 1, business + 2);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TEMPORARY TABLE test_entries LIKE hr_time_entries;
         INSERT INTO test_entries (owner_id,business_id,employee_id,date,duration_minutes,status)
         VALUES (7,{business},1,UTC_DATE() - INTERVAL 1 DAY,540,'approved'),
                (7,{business},2,UTC_DATE() - INTERVAL 2 DAY,900,'approved'),
                (7,{business},3,UTC_DATE(),900,'approved'),
                (7,{second},4,UTC_DATE() - INTERVAL 1 DAY,700,'submitted'),
                (7,{opted_out},5,UTC_DATE() - INTERVAL 1 DAY,900,'approved');
         ALTER TABLE test_entries RENAME TO hr_time_entries;
         CREATE TEMPORARY TABLE test_config LIKE hr_overtime_config;
         INSERT INTO test_config (owner_id,business_id,daily_threshold_minutes,default_multiplier,auto_detect_enabled)
         VALUES (8,{second},600,1.5,TRUE),(7,{business},480,1.5,TRUE),(9,{opted_out},480,1.5,FALSE);
         ALTER TABLE test_config RENAME TO hr_overtime_config;"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxOvertimeRepository::new(pool.clone());
    let mut runs = Vec::new();
    for _ in 0..2 {
        runs.push(OvertimeService::run_daily_detection(&repository).await);
    }
    let flagged: Vec<(i64, i64, i32, String, bool)> = sqlx::query_as(
        "SELECT business_id, employee_id, planned_extra_minutes, status, \
                date = UTC_DATE() - INTERVAL 1 DAY \
         FROM hr_overtime_requests WHERE business_id BETWEEN ? AND ? ORDER BY employee_id",
    )
    .bind(business)
    .bind(opted_out)
    .fetch_all(&pool)
    .await
    .unwrap();
    sqlx::query("DELETE FROM hr_overtime_requests WHERE business_id BETWEEN ? AND ?")
        .bind(business)
        .bind(opted_out)
        .execute(&pool)
        .await
        .unwrap();

    for run in runs {
        run.unwrap();
    }
    assert_eq!(
        flagged,
        [
            (business, 1, 60, "flagged".to_string(), true),
            (second, 4, 100, "flagged".to_string(), true),
        ]
    );
}
