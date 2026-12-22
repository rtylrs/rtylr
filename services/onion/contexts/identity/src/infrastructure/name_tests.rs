use super::IdentityRepository;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn names_are_returned_for_owners_and_members_of_the_business_only() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPool::connect(&url).await.unwrap();
    let repository = IdentityRepository::new(pool.clone());
    let mut users = Vec::new();
    for name in ["Owner", "Member", "Outsider"] {
        let id =
            sqlx::query("INSERT INTO users (email, full_name, password_hash) VALUES (?, ?, '')")
                .bind(format!("{}@example.invalid", uuid::Uuid::new_v4()))
                .bind(name)
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_id() as i64;
        users.push(id);
    }
    let business = sqlx::query("INSERT INTO businesses (owner_id, name, slug) VALUES (?, ?, ?)")
        .bind(users[0])
        .bind(uuid::Uuid::new_v4().to_string())
        .bind(uuid::Uuid::new_v4().to_string())
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_id() as i64;
    sqlx::query(
        "INSERT INTO authorization_business_members (business_id, user_id, status) VALUES (?, ?, 'active')",
    )
    .bind(business)
    .bind(users[1])
    .execute(&pool)
    .await
    .unwrap();

    let mut names = Vec::new();
    for user in &users {
        names.push(repository.business_user_name(business, *user).await);
    }

    sqlx::query("DELETE FROM authorization_business_members WHERE business_id = ?")
        .bind(business)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM businesses WHERE id = ?")
        .bind(business)
        .execute(&pool)
        .await
        .unwrap();
    for user in &users {
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(user)
            .execute(&pool)
            .await
            .unwrap();
    }
    assert_eq!(
        names,
        [
            Ok("Owner".to_string()),
            Ok("Member".to_string()),
            Ok(String::new())
        ]
    );
}
