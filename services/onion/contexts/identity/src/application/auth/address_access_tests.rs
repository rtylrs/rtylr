use std::sync::Arc;
use std::time::Duration;

use onion_platform::backplane::Backplane;
use sqlx::MySqlPool;

use super::hash_password;
use crate::application::IdentityService;
use crate::domain::{GoogleUser, UserError};
use crate::infrastructure::IdentityRepository;

pub(super) const PASSWORD: &str = "Fixture-Passw0rd!";

pub(super) struct Account {
    pub id: i64,
    pub stored: String,
    pub username: String,
    /// The same address as someone may type it.
    pub typed: [String; 3],
}

pub(super) async fn service() -> (IdentityService, MySqlPool) {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let service = IdentityService::new(
        IdentityRepository::new(pool.clone()),
        "fixture",
        Duration::from_secs(60),
    )
    .with_backplane(Arc::new(Backplane::from_env().unwrap()));
    (service, pool)
}

pub(super) async fn account(pool: &MySqlPool, name: &str) -> Account {
    let unique = uuid::Uuid::new_v4().simple().to_string();
    let stored = format!("{name}-{unique}@example.test");
    let username = format!("fixture{}", &unique[..12]);
    let id = sqlx::query("INSERT INTO users (email, username, password_hash) VALUES (?, ?, ?)")
        .bind(&stored)
        .bind(&username)
        .bind(hash_password(PASSWORD).unwrap())
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64;
    Account {
        id,
        typed: [
            stored.clone(),
            stored.to_uppercase(),
            format!("  {} ", stored.to_lowercase()),
        ],
        stored,
        username,
    }
}

/// One account stored in lower case and one with capitals.
async fn accounts(pool: &MySqlPool) -> [Account; 2] {
    [
        account(pool, "sam").await,
        account(pool, "Sam.Capitals").await,
    ]
}

/// Where mail to this address went, as it was written.
pub(super) async fn mail(pool: &MySqlPool, address: &str) -> Vec<String> {
    sqlx::query_scalar("SELECT to_email FROM email_jobs WHERE to_email = ? ORDER BY id")
        .bind(address)
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Removes the account and its mail.
pub(super) async fn remove(pool: &MySqlPool, account: &Account) {
    sqlx::query("DELETE FROM user_email_verification_tokens WHERE user_id = ?")
        .bind(account.id)
        .execute(pool)
        .await
        .unwrap();
    for delete in [
        "DELETE FROM email_jobs WHERE to_email = ?",
        "DELETE FROM users WHERE email = ?",
    ] {
        sqlx::query(delete)
            .bind(&account.stored)
            .execute(pool)
            .await
            .unwrap();
    }
}

/// Signs in with Google and gives the account and whether it is new.
pub(super) async fn google(
    service: &IdentityService,
    email: &str,
) -> Result<(i64, bool), UserError> {
    let user = GoogleUser {
        email: email.into(),
        name: "Fixture".into(),
        email_verified: true,
    };
    let result = service.link_google_user(&user, "", None, "").await?;
    Ok((result.user_id, result.is_new))
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn account_mail_goes_to_the_stored_address() {
    let (service, pool) = service().await;
    for account in accounts(&pool).await {
        for typed in &account.typed {
            service.request_password_reset(typed).await.unwrap();
            service.issue_email_verification_code(typed).await.unwrap();
        }
        assert_eq!(
            mail(&pool, &account.stored).await,
            vec![account.stored.clone(); 6]
        );
        remove(&pool, &account).await;
    }
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn sign_in_accepts_capitals_and_spaces() {
    let (service, pool) = service().await;
    for account in accounts(&pool).await {
        let username = [account.username.clone(), account.username.to_uppercase()];
        for typed in account.typed.iter().chain(&username) {
            let signed_in = service.authenticate(typed, PASSWORD).await;
            assert_eq!(signed_in.unwrap(), account.id, "{typed}");
        }
        for typed in &account.typed {
            assert_eq!(google(&service, typed).await.unwrap(), (account.id, false));
        }
        for typed in &account.typed[..2] {
            let found = service.account_by_email(typed).await.unwrap();
            assert_eq!(found, Some(account.id));
        }
        remove(&pool, &account).await;
    }
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn a_taken_address_cannot_register() {
    let (service, pool) = service().await;
    for account in accounts(&pool).await {
        for typed in &account.typed {
            assert!(service.email_exists(typed).await.unwrap(), "{typed}");
            assert!(matches!(
                service.register(typed, PASSWORD, "Fixture", "").await,
                Err(UserError::UserAlreadyExists)
            ));
        }
        remove(&pool, &account).await;
    }
}
