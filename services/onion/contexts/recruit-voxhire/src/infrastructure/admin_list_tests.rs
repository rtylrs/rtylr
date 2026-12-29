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

#[test]
fn total_is_known_only_from_the_last_page() {
    assert_eq!(total_from_page(3, 10, 0), Some(3));
    assert_eq!(total_from_page(3, 10, 20), Some(23));
    assert_eq!(total_from_page(0, 10, 0), Some(0));
    assert_eq!(total_from_page(10, 10, 0), None);
    assert_eq!(total_from_page(0, 10, 20), None);
}

async fn seeded() -> Repository {
    let repository = repository(&[
        "careers",
        "voxire_career_applications",
        "voxhire_talent_applications",
        "voxhire_shortlists",
        "voxhire_shortlist_items",
    ])
    .await;
    run(
        &repository,
        "INSERT INTO careers (id,owner_id,slug,title,details,is_active,created_at) VALUES \
           (1,71,'cook','Cook','d',1,'2001-01-01'),(2,71,'cook-2','Waiter','d',1,'2001-01-02'), \
           (3,72,'cook','Other','d',1,'2001-01-03'); \
         INSERT INTO voxire_career_applications \
           (id,job_id,name,email,status,cv_key,cv_processing_status,cv_extracted_text,created_at) VALUES \
           (1,1,'Ann','a@example.test','new','k1','processed','knife skills','2001-02-01'), \
           (2,1,'Ben','b@example.test','hired','k2','error',NULL,'2001-02-03'), \
           (3,2,'Cat','c@example.test','new','','pending',NULL,'2001-02-05'), \
           (4,3,'Dan','d@example.test','new','k4','error','knife skills','2001-02-06'); \
         INSERT INTO voxhire_talent_applications \
           (id,full_name,email,consent,cv_key,cv_processing_status,cv_extracted_text,created_at) VALUES \
           (1,'Eve','e@example.test',1,'k5','pending','knife sharpening','2001-02-02'), \
           (2,'Fay','f@example.test',1,NULL,'pending',NULL,'2001-02-04')",
    )
    .await;
    repository
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn candidate_pages_merge_both_sources_and_apply_every_filter() {
    let repository = seeded().await;
    let cases = [
        ("", "", "", 50, 0, "Cat Fay Ben Eve Ann", 5),
        ("", "", "", 2, 0, "Cat Fay", 5),
        ("", "", "", 2, 2, "Ben Eve", 5),
        ("", "", "", 2, 8, "", 5),
        ("", "career", "", 50, 0, "Cat Ben Ann", 3),
        ("", "talent", "", 1, 0, "Fay", 2),
        ("", "nowhere", "", 50, 0, "", 0),
        ("", "all", "pending", 50, 0, "Cat Fay Eve", 3),
        ("", "career", "error", 50, 0, "Ben", 1),
        ("KNIFE", "", "", 50, 0, "Eve Ann", 2),
        ("knife", "", "", 1, 0, "Eve", 2),
        ("knife cook", "", "", 50, 0, "Ann", 1),
        ("knife", "talent", "pending", 50, 0, "Eve", 1),
    ];
    for (query, source, cv_status, limit, offset, names, total) in cases {
        let filter = CandidateFilter {
            query: query.into(),
            source: source.into(),
            cv_status: cv_status.into(),
            limit,
            offset,
        };
        let (found, count) = repository.list_candidates(71, &filter).await.unwrap();
        let found: Vec<_> = found.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(
            (found.join(" ").as_str(), count),
            (names, total),
            "{filter:?}"
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn cv_jobs_list_failures_first_and_skip_people_without_a_cv() {
    let repository = seeded().await;
    for (query, source, names) in [
        ("", "", "Ben Eve Ann"),
        ("", "talent", "Eve"),
        ("knife", "", "Eve Ann"),
        ("", "nowhere", ""),
    ] {
        let filter = CandidateFilter {
            query: query.into(),
            source: source.into(),
            ..Default::default()
        };
        let found = repository.list_cv_jobs(71, &filter).await.unwrap();
        let found: Vec<_> = found.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(found.join(" "), names, "{filter:?}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn shortlists_keep_their_own_candidates_in_rank_order() {
    let repository = seeded().await;
    let shortlist = |job_id, name: &str| ShortlistInput {
        job_id,
        name: name.into(),
        status: "draft".into(),
        ..Default::default()
    };
    let first = repository
        .create_shortlist(71, &shortlist(1, "A"))
        .await
        .unwrap();
    let second = repository
        .create_shortlist(71, &shortlist(2, "B"))
        .await
        .unwrap();
    assert_eq!(
        (first.name.as_str(), first.job_title.as_str()),
        ("A", "Cook")
    );
    assert!(repository
        .create_shortlist(71, &shortlist(3, "C"))
        .await
        .is_err());
    for (shortlist_id, application_id, rank) in
        [(first.id, 1, 2), (second.id, 3, 1), (first.id, 2, 1)]
    {
        let item = ShortlistItemInput {
            shortlist_id,
            application_id,
            rank,
            ..Default::default()
        };
        repository.add_shortlist_item(71, &item).await.unwrap();
    }
    let mut found: Vec<_> = repository
        .list_shortlists(71, 0)
        .await
        .unwrap()
        .into_iter()
        .map(|list| {
            let names: Vec<_> = list
                .items
                .into_iter()
                .map(|item| item.candidate_name)
                .collect();
            (list.name, names.join(" "))
        })
        .collect();
    found.sort();
    let expected = [("A", "Ben Ann"), ("B", "Cat")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(found, expected);
    assert_eq!(repository.list_shortlists(71, 2).await.unwrap().len(), 1);
    assert!(repository.list_shortlists(72, 0).await.unwrap().is_empty());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn openings_count_applications_and_new_slugs_skip_taken_ones() {
    let repository = seeded().await;
    let counts = |page: OpeningPage| {
        let rows: Vec<_> = page
            .openings
            .iter()
            .map(|opening| (opening.id, opening.new_count, opening.total_count))
            .collect();
        (rows, page.total)
    };
    let page = repository.list_openings_page(71, 10, 0).await.unwrap();
    assert_eq!(counts(page), (vec![(2, 1, 1), (1, 1, 2)], 2));
    let page = repository.list_openings_page(71, 1, 1).await.unwrap();
    assert_eq!(counts(page), (vec![(1, 1, 2)], 2));

    let input = CareerInput {
        title: "Cook".into(),
        details: "d".into(),
        ..Default::default()
    };
    let created = repository.create_career(71, &input).await.unwrap();
    assert_eq!(created.slug, "cook-3");
    let same = CareerInput {
        id: created.id,
        ..input.clone()
    };
    assert_eq!(
        repository.update_career(71, &same).await.unwrap().slug,
        "cook-3"
    );
    assert_eq!(
        repository.create_career(73, &input).await.unwrap().slug,
        "cook"
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn admins_are_found_whatever_the_capitals() {
    let repository = repository(&["voxhire_admins"]).await;
    let admin = repository
        .create_admin("Sam@example.test", "hash", "Sam")
        .await
        .unwrap();
    for typed in ["Sam@example.test", "sam@example.test", "SAM@example.test"] {
        let found = repository.get_admin_by_email(typed).await.unwrap();
        assert_eq!(found.id, admin);
    }
    assert!(matches!(
        repository.get_admin_by_email("kim@example.test").await,
        Err(AppError::AdminNotFound)
    ));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn admins_are_found_by_their_exact_address() {
    let repository = repository(&["voxhire_admins"]).await;
    let admin = repository
        .create_admin("Rene@example.test", "hash", "Rene")
        .await
        .unwrap();
    for typed in ["Rene@example.test", "rene@example.test"] {
        let found = repository.get_admin_by_email(typed).await.unwrap();
        assert_eq!(found.id, admin);
    }
    for other in ["rené@example.test", "rene@éxample.test"] {
        assert!(matches!(
            repository.get_admin_by_email(other).await,
            Err(AppError::AdminNotFound)
        ));
    }
}
