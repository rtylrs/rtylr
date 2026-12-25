use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn opening_a_cycle_gives_each_active_employee_one_self_review() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in [
        "hr_employees",
        "hr_performance_review_cycles",
        "hr_performance_reviews",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::raw_sql(
        "INSERT INTO hr_employees (id,owner_id,business_id,first_name,last_name,email,status) \
         VALUES (1,71,71,'A','A','a@example.test','active'), \
                (2,71,71,'B','B','b@example.test','terminated'), \
                (3,71,71,'C','C','c@example.test','active'), \
                (4,72,72,'D','D','d@example.test','active')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxPerformanceRepository::new(pool);
    let params = CreateReviewCycleParams {
        name: "2001".to_string(),
        cycle_type: "annual".to_string(),
        period_start: "2001-01-01".to_string(),
        period_end: "2001-12-31".to_string(),
    };
    let cycle = repository.create_review_cycle(71, &params).await.unwrap();
    repository.open_review_cycle(71, cycle.id).await.unwrap();
    let (reviews, total) = repository.list_reviews(71, cycle.id, 10, 0).await.unwrap();
    let mut found: Vec<_> = reviews
        .iter()
        .map(|review| {
            (
                review.employee_id,
                review.reviewer_employee_id,
                review.review_type.as_str(),
                review.status.as_str(),
            )
        })
        .collect();
    found.sort_unstable();
    assert_eq!(found, [(1, 1, "self", "draft"), (3, 3, "self", "draft")]);
    assert_eq!(total, 2);
    assert_eq!(
        repository.list_reviews(71, cycle.id, 1, 0).await.unwrap().1,
        2
    );
    assert_eq!(
        repository
            .get_review_cycle(71, cycle.id)
            .await
            .unwrap()
            .status,
        "open"
    );

    // Opening again would repeat the reviews, so nothing changes.
    assert!(repository.open_review_cycle(71, cycle.id).await.is_err());
    assert_eq!(
        repository
            .list_reviews(71, cycle.id, 10, 0)
            .await
            .unwrap()
            .1,
        2
    );

    let mut staff = sqlx::QueryBuilder::<sqlx::MySql>::new(
        "INSERT INTO hr_employees (owner_id,business_id,first_name,last_name,email,status) ",
    );
    staff.push_values(0..501, |mut row, n| {
        row.push("74,74,'A','A'")
            .push_bind(format!("{n}@example.test"))
            .push("'active'");
    });
    staff.build().execute(&repository.pool).await.unwrap();
    let large = repository.create_review_cycle(74, &params).await.unwrap();
    repository.open_review_cycle(74, large.id).await.unwrap();
    assert_eq!(
        repository.list_reviews(74, large.id, 1, 0).await.unwrap().1,
        501
    );

    let empty = repository.create_review_cycle(73, &params).await.unwrap();
    repository.open_review_cycle(73, empty.id).await.unwrap();
    assert_eq!(
        repository
            .list_reviews(73, empty.id, 10, 0)
            .await
            .unwrap()
            .1,
        0
    );
}
