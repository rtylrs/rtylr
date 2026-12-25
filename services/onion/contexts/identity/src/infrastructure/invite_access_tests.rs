use std::time::Duration;

use sqlx::MySqlPool;

use super::IdentityRepository;
use crate::application::IdentityService;
use crate::domain::UserError;

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn a_link_left_over_after_joining_cannot_set_the_password() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let run = |sql: String| {
        let pool = pool.clone();
        async move {
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_id()
        }
    };
    let email = uuid::Uuid::new_v4();
    let user = run(format!(
        "INSERT INTO users (email, password_hash) VALUES ('{email}@example.invalid', '')"
    ))
    .await;
    let business = run(format!(
        "INSERT INTO businesses (name, owner_id) VALUES ('Invite {user}', 0)"
    ))
    .await;
    run(format!(
        "INSERT INTO authorization_business_members (business_id, user_id, member_type, status) \
         VALUES ({business}, {user}, 'member', 'pending')"
    ))
    .await;
    let links = [(); 2].map(|()| uuid::Uuid::new_v4().simple().to_string());
    for link in &links {
        run(format!(
            "INSERT INTO invite_tokens (user_id, business_id, token, expires_at) \
             VALUES ({user}, {business}, '{link}', NOW() + INTERVAL 1 DAY)"
        ))
        .await;
    }
    let service = IdentityService::new(
        IdentityRepository::new(pool.clone()),
        "fixture",
        Duration::ZERO,
    );

    let joined = service.accept_invite(&links[0], "Fixture-Passw0rd!").await;
    assert_eq!(joined.unwrap(), user as i64);
    assert!(matches!(
        service.accept_invite(&links[1], "Another-Passw0rd!").await,
        Err(UserError::InviteTokenAlreadyUsed)
    ));
}
