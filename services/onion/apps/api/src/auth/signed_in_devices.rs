//! The list of signed in devices through the real sign-in check.

use super::*;
use axum::body::Body;
use axum::middleware::from_fn_with_state;
use axum::Router;
use onion_hub_admin::security::{SecurityRepository, SecurityService};
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::backplane::Backplane;
use serde_json::Value;
use sqlx::mysql::MySqlPool;
use std::time::Duration;
use tower::ServiceExt;

struct Fixture {
    pool: MySqlPool,
    identity: Arc<IdentityService>,
    app: Router,
}

struct SignIn {
    user: i64,
    business: i64,
    token: String,
    refresh: String,
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

impl Fixture {
    async fn new() -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let identity = Arc::new(IdentityService::new(
            IdentityRepository::new(pool.clone()),
            String::new(),
            Duration::ZERO,
        ));
        let service = Arc::new(SecurityService::new(
            SecurityRepository::new(pool.clone()),
            Arc::new(Backplane::from_env().unwrap()),
            identity.clone(),
        ));
        let app = onion_hub_admin::security::router(service)
            .layer(from_fn_with_state(identity.clone(), auth_middleware));
        Self {
            pool,
            identity,
            app,
        }
    }

    /// The owner of a new business, signed in on one device.
    async fn owner(&self) -> SignIn {
        let pool = &self.pool;
        let business = insert(
            pool,
            "INSERT INTO businesses (name, owner_id) VALUES (CONCAT('Devices ', UUID()), 0)".into(),
        )
        .await;
        let user = insert(
            pool,
            format!(
                "INSERT INTO users (email, password_hash, full_name, business_id) \
                 VALUES ('devices-{business}@example.invalid', '', 'Owner', {business})"
            ),
        )
        .await;
        insert(
            pool,
            format!("UPDATE businesses SET owner_id = {user} WHERE id = {business}"),
        )
        .await;
        insert(
            pool,
            format!(
                "INSERT INTO user_provisioning_states \
                    (user_id, business_id, mode, state, email_verified) \
                 VALUES ({user}, {business}, 'direct_credentials', 'active', TRUE)"
            ),
        )
        .await;
        let (session, refresh) = self
            .identity
            .create_session(user, "email", "192.0.2.7", "laptop")
            .await
            .unwrap();
        let token = self
            .identity
            .generate_token_with_session_and_platform(user, session, 0)
            .await
            .unwrap();
        SignIn {
            user,
            business,
            token,
            refresh,
        }
    }

    async fn call(&self, who: &SignIn, method: Method, path: &str) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/hub/security/v1/{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", who.token))
            .header("X-Business-Id", who.business.to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// How many devices the person is shown, and whether the first is this one.
    async fn listed(&self, who: &SignIn) -> (usize, bool) {
        let (status, body) = self.call(who, Method::GET, "state").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let rows = &body["state"]["active_sessions"];
        (
            rows.as_array().map_or(0, Vec::len),
            rows[0]["is_current"] == true,
        )
    }

    async fn set_code_check(&self, who: &SignIn, last_verified: &str) {
        insert(
            &self.pool,
            format!(
                "UPDATE user_provisioning_states SET mfa_required = TRUE, mfa_enrolled = TRUE, \
                    last_mfa_verified_at = {last_verified} WHERE user_id = {}",
                who.user
            ),
        )
        .await;
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_devices_are_listed_after_the_code_check() {
    let fixture = Fixture::new().await;
    let owner = fixture.owner().await;
    assert_eq!(fixture.listed(&owner).await, (1, true));

    fixture.set_code_check(&owner, "NULL").await;
    assert_eq!(fixture.listed(&owner).await, (0, false));
    fixture.set_code_check(&owner, "NOW()").await;
    assert_eq!(fixture.listed(&owner).await, (1, true));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn signing_out_everywhere_empties_the_list_of_that_person_only() {
    let fixture = Fixture::new().await;
    let owner = fixture.owner().await;
    let other = fixture.owner().await;

    let (status, body) = fixture
        .call(&owner, Method::POST, "invalidate-sessions")
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, _) = fixture.call(&owner, Method::GET, "state").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(fixture
        .identity
        .refresh_session(&owner.refresh)
        .await
        .is_err());
    // A new token for the same person lists none of the earlier sign-ins.
    let again = SignIn {
        token: fixture.identity.generate_token(owner.user).await.unwrap(),
        ..owner
    };
    assert_eq!(fixture.listed(&again).await, (0, false));

    assert_eq!(fixture.listed(&other).await, (1, true));
    assert!(fixture
        .identity
        .refresh_session(&other.refresh)
        .await
        .is_ok());
}
