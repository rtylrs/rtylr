mod locations;
mod register_types;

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

/// Copies the tables into a scratch database, which the test drops when it passes.
/// Temporary tables would not do: MySQL cannot read one twice in a query. Tables the
/// tests only read are views of the originals.
async fn business_fixture(options: MySqlPoolOptions) -> (sqlx::MySqlPool, IdentityService) {
    let pool = options
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                let (source, scratch): (String, String) =
                    sqlx::query_as("SELECT DATABASE(), CONCAT('access_', CONNECTION_ID())")
                        .fetch_one(&mut *conn)
                        .await?;
                let source = source.replace('`', "``");
                sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                    "DROP DATABASE IF EXISTS {scratch}; \
                         CREATE DATABASE {scratch}; USE {scratch}"
                )))
                .execute(&mut *conn)
                .await?;
                for table in [
                    "users",
                    "businesses",
                    "user_provisioning_states",
                    "authorization_business_members",
                    "authorization_roles",
                    "authorization_role_permissions",
                    "authorization_license_assignments",
                    "authorization_role_assignments",
                    "authorization_role_assignment_scopes",
                    "user_group_members",
                    "subscriptions",
                    "pos_users",
                    "pos_business_settings",
                    "pos_audit_log",
                    "pos_locations",
                    "pos_location_creation_locks",
                    // The location list says which warehouse each location sells from.
                    "erp_warehouses",
                    "erp_business_settings",
                ] {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                        "CREATE TABLE {table} LIKE `{source}`.{table}"
                    )))
                    .execute(&mut *conn)
                    .await?;
                }
                for table in [
                    "plans",
                    "manual_access_grants",
                    "authorization_permission_catalog",
                    "user_sessions",
                    "hr_employees",
                ] {
                    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                        "CREATE VIEW {table} AS SELECT * FROM `{source}`.{table}"
                    )))
                    .execute(&mut *conn)
                    .await?;
                }
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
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
    let identity = IdentityService::new(
        IdentityRepository::new(pool.clone()),
        String::new(),
        Duration::ZERO,
    );
    (pool, identity)
}

async fn drop_scratch(pool: &sqlx::MySqlPool) {
    let scratch: String = sqlx::query_scalar("SELECT DATABASE()")
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(scratch.starts_with("access_"));
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {scratch}")))
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn changing_defaults_cannot_redirect_register_access() {
    let (pool, identity) = business_fixture(MySqlPoolOptions::new()).await;
    let (app, permission) =
        feature_permission_for_request(&Method::GET, "/pos/supplier/v1/suppliers").unwrap();
    let repo = IdentityRepository::new(pool.clone());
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
    drop_scratch(&pool).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn writes_require_a_business_at_validation_and_replay_only_in_that_business() {
    use axum::{body::Body, handler::Handler, middleware::from_fn_with_state, Extension};
    use onion_platform::idempotency::{
        idempotency_middleware, IdempotencyState, IDEMPOTENCY_HEADER,
    };

    use std::sync::atomic::{AtomicBool, Ordering};
    // Assign the default after validation reads the account, before effective_access runs.
    let assign_default = Arc::new(AtomicBool::new(false));
    let pending = assign_default.clone();
    let options = MySqlPoolOptions::new().after_release(move |conn, _| {
        let assign = pending.swap(false, Ordering::SeqCst);
        Box::pin(async move {
            if assign {
                sqlx::query("UPDATE users SET business_id=1 WHERE id=9")
                    .execute(conn)
                    .await?;
            }
            Ok(true)
        })
    });
    let (pool, identity) = business_fixture(options).await;
    sqlx::query("UPDATE users SET is_console_admin=TRUE WHERE id=9")
        .execute(&pool)
        .await
        .unwrap();
    let token = identity.generate_token(9).await.unwrap();
    let handler =
        (|Extension(user): Extension<AuthUser>| async move { user.business_id.to_string() })
            .layer(from_fn_with_state(
                Arc::new(IdempotencyState::new(None)),
                idempotency_middleware,
            ))
            .layer(from_fn_with_state(Arc::new(identity), auth_middleware));
    let send = |method| {
        let request = Request::builder()
            .method(method)
            .uri("/pos/supplier/v1/suppliers")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(IDEMPOTENCY_HEADER, "supplier-create")
            .body(Body::empty())
            .unwrap();
        handler.clone().call(request, ())
    };
    for method in [Method::POST, Method::PUT, Method::PATCH, Method::GET] {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("UPDATE users SET business_id=NULL WHERE id=9")
            .execute(&mut *conn)
            .await
            .unwrap();
        conn.return_to_pool().await;
        assign_default.store(true, Ordering::SeqCst);
        let response = send(method.clone()).await;
        if method == Method::GET {
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                axum::body::to_bytes(response.into_body(), 32)
                    .await
                    .unwrap(),
                "1"
            );
        } else {
            assert_eq!(response.status(), StatusCode::CONFLICT);
        }
    }
    for business in [1, 2] {
        sqlx::query("UPDATE users SET business_id=? WHERE id=9")
            .bind(business)
            .execute(&pool)
            .await
            .unwrap();
        for replay in [false, true] {
            let response = send(Method::POST).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(
                response.headers().contains_key("idempotent-replayed"),
                replay
            );
            let body = axum::body::to_bytes(response.into_body(), 32)
                .await
                .unwrap();
            assert_eq!(body, business.to_string());
        }
    }
    drop_scratch(&pool).await;
}
