use super::*;
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn managers_see_every_request_and_staff_see_only_their_own() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE test_staff AS SELECT * FROM hr_staff LIMIT 0;
         INSERT INTO test_staff (id,owner_id,business_id,user_id,first_name,last_name,email,role,start_date)
         VALUES (1,7,71,9,'Alex','One','one@example.test','staff','2001-01-01'),
                (2,7,71,10,'Sam','Two','two@example.test','staff','2001-01-01'),
                (3,8,72,9,'Alex','Other','other@example.test','staff','2001-01-01');
         ALTER TABLE test_staff RENAME TO hr_staff;
         CREATE TEMPORARY TABLE test_requests LIKE hr_time_off_requests;
         INSERT INTO test_requests (id,owner_id,business_id,staff_id,type,start_date,end_date,days_count,created_at)
         VALUES (1,7,71,1,'vacation','2001-01-02','2001-01-02',1,'2001-01-01'),
                (2,7,71,2,'vacation','2001-01-02','2001-01-02',1,'2001-01-03'),
                (3,7,71,1,'sick','2001-01-04','2001-01-04',1,'2001-01-01'),
                (4,7,71,99,'sick','2001-01-04','2001-01-04',1,'2001-01-02'),
                (5,8,72,3,'sick','2001-01-04','2001-01-04',1,'2001-01-02');
         ALTER TABLE test_requests RENAME TO hr_time_off_requests;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let repository = SqlxTimeOffRepository::new(pool);
    let ids = |requests: Vec<TimeOffRequest>| {
        requests
            .into_iter()
            .map(|request| (request.id, request.staff_name))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(repository.list_time_off_requests(71).await.unwrap()),
        [
            (2, "Sam Two".to_string()),
            (4, String::new()),
            (3, "Alex One".to_string()),
            (1, "Alex One".to_string()),
        ]
    );
    assert_eq!(
        ids(repository
            .list_time_off_requests_for_user(71, 9)
            .await
            .unwrap()),
        [(3, "Alex One".to_string()), (1, "Alex One".to_string())]
    );
}
