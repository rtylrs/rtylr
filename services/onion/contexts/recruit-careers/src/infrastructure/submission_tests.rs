use super::*;
use sqlx::mysql::MySqlPoolOptions;

async fn repository(tables: &[&str]) -> Repository {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in tables {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    Repository::new(pool)
}

async fn run(repository: &Repository, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&repository.pool)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn export_returns_every_submission_of_the_business_newest_first() {
    let repository = repository(&["careers_submissions"]).await;
    let rows: Vec<String> = (1..=250)
        .map(|id| {
            let status = if id % 2 == 0 { "new" } else { "hired" };
            format!("({id},9,71,71,'C{id}','c{id}@example.test','{status}','2001-01-01 00:00:00')")
        })
        .collect();
    run(
        &repository,
        &format!(
            "INSERT INTO careers_submissions \
             (id,career_id,owner_id,business_id,candidate_name,email,status,created_at) \
             VALUES {}, (900,9,72,72,'Other','o@example.test','new','2001-01-01 00:00:00'), \
                    (901,9,71,71,'Newest','n@example.test','new','2001-01-02 00:00:00')",
            rows.join(",")
        ),
    )
    .await;
    let ids = |found: Vec<Submission>| found.into_iter().map(|row| row.id).collect::<Vec<_>>();
    let all = repository
        .list_submissions_for_export(71, "")
        .await
        .unwrap();
    assert_eq!(all[0].candidate_name, "Newest");
    assert_eq!(all[0].phone, "");
    let mut expected = vec![901];
    expected.extend((1..=250).rev());
    assert_eq!(ids(all), expected);
    let hired = repository
        .list_submissions_for_export(71, "hired")
        .await
        .unwrap();
    assert_eq!(hired.len(), 125);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn reordering_sections_only_moves_the_listed_sections_of_the_business() {
    let repository = repository(&["careers_sections"]).await;
    run(
        &repository,
        "INSERT INTO careers_sections (id,owner_id,business_id,kind,position,enabled) VALUES \
         (1,71,71,'text',7,1),(2,71,71,'text',8,1),(3,71,71,'text',9,1),(4,72,72,'text',5,1)",
    )
    .await;
    repository.reorder_sections(71, &[]).await.unwrap();
    // Section 2 is listed twice and keeps its last place. Section 4 belongs to another business.
    repository
        .reorder_sections(71, &[2, 1, 4, 2])
        .await
        .unwrap();
    let positions: Vec<(i64, i32)> =
        sqlx::query_as("SELECT id, position FROM careers_sections ORDER BY id")
            .fetch_all(&repository.pool)
            .await
            .unwrap();
    assert_eq!(positions, [(1, 1), (2, 3), (3, 9), (4, 5)]);
}
