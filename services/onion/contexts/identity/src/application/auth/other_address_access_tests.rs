use super::address_access_tests::{account, google, mail, remove, service, Account, PASSWORD};
use crate::domain::UserError;

/// Accounts with another address and username that are not theirs.
async fn accounts(pool: &sqlx::MySqlPool) -> Vec<(Account, [String; 2], String)> {
    let mut accounts = Vec::new();
    for (name, other) in [
        ("rene", "rené"),
        ("Rene.Capitals", "René.capitals"),
        ("zoé", "zoe"),
    ] {
        let account = account(pool, name).await;
        let others = [
            account.stored.replacen(name, other, 1),
            account.stored.replace("example", "éxample"),
        ];
        let username = account.username.replacen('e', "é", 1);
        accounts.push((account, others, username));
    }
    accounts
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn account_mail_needs_the_exact_address() {
    let (service, pool) = service().await;
    for (account, others, _) in accounts(&pool).await {
        for other in &others {
            assert!(service.request_password_reset(other).await.is_ok());
            assert!(matches!(
                service.issue_email_verification_code(other).await,
                Err(UserError::UserNotFound)
            ));
            assert!(mail(&pool, other).await.is_empty(), "{other}");
        }
        assert!(mail(&pool, &account.stored).await.is_empty());
        for typed in &account.typed {
            service.request_password_reset(typed).await.unwrap();
        }
        assert_eq!(
            mail(&pool, &account.stored).await,
            vec![account.stored.clone(); 3]
        );
        remove(&pool, &account).await;
    }
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn sign_in_needs_the_exact_address_or_username() {
    let (service, pool) = service().await;
    for (account, others, username) in accounts(&pool).await {
        for typed in &account.typed {
            assert_eq!(
                service.authenticate(typed, PASSWORD).await.unwrap(),
                account.id
            );
            assert_eq!(google(&service, typed).await.unwrap(), (account.id, false));
        }
        for other in others.iter().chain([&username]) {
            assert!(
                matches!(
                    service.authenticate(other, PASSWORD).await,
                    Err(UserError::InvalidCredentials)
                ),
                "{other}"
            );
        }
        for other in &others {
            assert!(
                matches!(
                    google(&service, other).await,
                    Err(UserError::UserAlreadyExists)
                ),
                "{other}"
            );
            assert_eq!(service.account_by_email(other).await.unwrap(), None);
        }
        remove(&pool, &account).await;
    }
}

#[tokio::test]
#[ignore = "requires a migrated MySQL database"]
async fn a_similar_address_still_cannot_register() {
    let (service, pool) = service().await;
    for (account, others, _) in accounts(&pool).await {
        for other in &others {
            assert!(service.email_exists(other).await.unwrap(), "{other}");
            assert!(service
                .register(other, PASSWORD, "Fixture", "")
                .await
                .is_err());
        }
        remove(&pool, &account).await;
    }
}
