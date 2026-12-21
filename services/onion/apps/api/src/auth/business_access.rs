use super::*;
use onion_identity::infrastructure::IdentityRepository;
use sqlx::mysql::MySqlPoolOptions;
use std::time::Duration;

#[test]
fn only_bind_a_positive_business_consistent_with_the_claim() {
    for (claim, resolved, accepted) in [
        (1, 1, true),
        (0, 2, true),
        (-1, 2, true),
        (1, 2, false),
        (1, 0, false),
        (0, 0, false),
        (0, -1, false),
    ] {
        let mut user = AuthUser {
            business_id: claim,
            ..Default::default()
        };
        let access = EffectiveAccess {
            business_id: resolved,
            ..Default::default()
        };
        assert_eq!(bind_business_access(&mut user, access), accepted);
        assert_eq!(user.business_id, if accepted { resolved } else { claim });
        assert_eq!(
            user.effective_access.map(|a| a.business_id),
            accepted.then_some(resolved)
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn changing_defaults_cannot_redirect_register_access() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| Box::pin(async move {
            for table in [
                "users", "businesses", "user_provisioning_states",
                "authorization_business_members", "authorization_roles",
                "authorization_role_permissions", "authorization_license_assignments",
                "authorization_role_assignments", "authorization_role_assignment_scopes",
                "user_group_members", "subscriptions",
            ] {
                sqlx::Executor::execute(&mut *conn, format!(
                    "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table}"
                ).as_str()).await?;
            }
            Ok(())
        }))
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO businesses (id,owner_id,name) VALUES (1,7,'First'),(2,9,'Second');
         INSERT INTO users (id,email,password_hash,business_id) VALUES
            (7,'owner@example.invalid','',1),(8,'admin@example.invalid','',1),
            (9,'cashier@example.invalid','',NULL),(10,'member@example.invalid','',1);
         INSERT INTO user_provisioning_states (user_id,business_id,mode,state,email_verified)
            SELECT id,1,'direct_credentials','active',TRUE FROM users;
         INSERT INTO authorization_business_members (business_id,user_id,member_type) VALUES
            (1,8,'admin'),(1,9,'member'),(1,10,'member');
         INSERT INTO authorization_roles (id,business_id,app_id,role_key,display_name)
            VALUES (11,1,'pos','cashier','Cashier'),(12,1,'pos','other','Other');
         INSERT INTO authorization_role_permissions (role_id,permission_key) VALUES (11,'pos:orders:view');
         INSERT INTO authorization_license_assignments (business_id,user_id,app_id)
            VALUES (1,9,'pos'),(1,10,'pos');
         INSERT INTO authorization_role_assignments (business_id,user_id,app_id,role_id)
            VALUES (1,9,'pos',11),(1,10,'pos',12);"
    ).execute(&pool).await.unwrap();
    let (app, permission) =
        feature_permission_for_request(&Method::GET, "/pos/supplier/v1/suppliers").unwrap();
    let repo = IdentityRepository::new(pool.clone());
    let identity = IdentityService::new(repo.clone(), String::new(), Duration::ZERO);
    let mut user = AuthUser {
        user_id: 9,
        business_id: repo.get_user_auth(9).await.unwrap().unwrap().business_id,
        ..Default::default()
    };
    assert!(identity
        .effective_access(user.business_id, 9)
        .await
        .is_err());
    sqlx::query("UPDATE users SET business_id=1 WHERE id=9")
        .execute(&pool)
        .await
        .unwrap();
    let access = identity
        .effective_access(user.business_id, 9)
        .await
        .unwrap();
    assert!(bind_business_access(&mut user, access));
    assert!(user.has_app_access(app) && has_feature_permission(&user, app, permission));
    sqlx::query("UPDATE users SET business_id=2 WHERE id=9")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        identity
            .resolve_business_id(user.business_id, 9)
            .await
            .unwrap(),
        1
    );
    sqlx::query(
        "UPDATE authorization_business_members SET status='revoked' WHERE business_id=1 AND user_id=9",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(identity
        .resolve_business_id(user.business_id, 9)
        .await
        .is_err());
    for (user_id, allowed) in [(7, true), (8, true), (9, false), (10, false)] {
        let mut user = AuthUser {
            user_id,
            business_id: 1,
            ..Default::default()
        };
        let access = identity.effective_access(1, user_id).await.unwrap();
        assert!(bind_business_access(&mut user, access));
        assert_eq!(
            user.has_app_access(app) && has_feature_permission(&user, app, permission),
            allowed,
            "user {user_id}"
        );
    }
}
