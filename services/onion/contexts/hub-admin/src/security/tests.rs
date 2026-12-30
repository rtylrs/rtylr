//! The list of signed in devices on the security page.

use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{ProvisioningState, ProvisioningStatus};
use onion_platform::backplane::Backplane;
use serde_json::Value;
use sqlx::MySqlPool;
use tower::ServiceExt;

use super::{SecurityRepository, SecurityService};

struct SameBusiness;

impl onion_platform::tenant::TenantResolver for SameBusiness {
    fn resolve_business_id<'a, 'b>(
        &'a self,
        business_id: i64,
        _user_id: i64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<i64, String>> + Send + 'b>>
    where
        'a: 'b,
        Self: 'b,
    {
        Box::pin(async move { Ok(business_id) })
    }
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

struct Fixture {
    pool: MySqlPool,
    routes: Router,
    businesses: [i64; 2],
    me: i64,
    other: i64,
}

impl Fixture {
    async fn new() -> Self {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await
            .unwrap();
        let mut people = [0; 2];
        for person in &mut people {
            *person = insert(
                &pool,
                format!(
                    "INSERT INTO users (email, password_hash, full_name) \
                     VALUES ('devices-{}@example.invalid', '', 'Devices')",
                    uuid::Uuid::new_v4()
                ),
            )
            .await;
        }
        let mut businesses = [0; 2];
        for business in &mut businesses {
            *business = insert(
                &pool,
                format!(
                    "INSERT INTO businesses (name, owner_id) \
                     VALUES (CONCAT('Devices ', UUID()), {})",
                    people[0]
                ),
            )
            .await;
        }
        let service = SecurityService::new(
            SecurityRepository::new(pool.clone()),
            Arc::new(Backplane::from_env().unwrap()),
            Arc::new(SameBusiness),
        );
        Self {
            pool,
            routes: super::router(Arc::new(service)),
            businesses,
            me: people[0],
            other: people[1],
        }
    }

    /// Signs a person in, `days_ago` days before today. `end` holds the two SQL
    /// values for the expiry and the revocation.
    async fn sign_in(
        &self,
        user: i64,
        business: i64,
        device: &str,
        days_ago: i64,
        end: &str,
    ) -> i64 {
        insert(
            &self.pool,
            format!(
                "INSERT INTO user_sessions \
                    (user_id, active_business_id, token_hash, ip_address, user_agent, created_at, \
                     expires_at, revoked_at) \
                 VALUES ({user}, {business}, 'hash-of-{device}', '192.0.2.7', '{device}', \
                     CURRENT_TIMESTAMP - INTERVAL {days_ago} DAY, {end})"
            ),
        )
        .await
    }

    async fn state(&self, user: i64, session_id: i64, mfa_verified: Option<bool>) -> Value {
        let user = AuthUser {
            user_id: user,
            business_id: self.businesses[0],
            session_id,
            provisioning_status: mfa_verified.map(|mfa_verified| ProvisioningStatus {
                mode: "direct_credentials".into(),
                state: ProvisioningState::Active,
                email_verified: true,
                password_change_required: false,
                mfa_required: true,
                mfa_enrolled: true,
                mfa_verified,
                recovery_available: false,
            }),
            ..Default::default()
        };
        let response = self
            .routes
            .clone()
            .layer(Extension(user))
            .oneshot(
                Request::get("/hub/security/v1/state")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["state"].take()
    }
}

/// The devices in an answer, and which of them is marked as this device.
fn devices(state: &Value) -> Vec<(String, bool)> {
    let rows = state["active_sessions"].as_array();
    rows.into_iter()
        .flatten()
        .map(|row| {
            (
                row["user_agent"].as_str().unwrap().to_string(),
                row["is_current"].as_bool().unwrap_or_default(),
            )
        })
        .collect()
}

const OPEN: &str = "CURRENT_TIMESTAMP + INTERVAL 1 DAY, NULL";

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_list_holds_a_persons_own_open_sign_ins_with_this_device_first() {
    let fixture = Fixture::new().await;
    let (me, [first, second]) = (fixture.me, fixture.businesses);
    let laptop = fixture.sign_in(me, first, "laptop", 5, OPEN).await;
    fixture.sign_in(me, second, "tablet", 9, OPEN).await;
    fixture.sign_in(me, first, "phone", 1, OPEN).await;
    for (device, end) in [
        (
            "signed-out",
            "CURRENT_TIMESTAMP + INTERVAL 1 DAY, CURRENT_TIMESTAMP",
        ),
        ("expired", "CURRENT_TIMESTAMP - INTERVAL 1 MINUTE, NULL"),
        ("no-expiry", "NULL, NULL"),
    ] {
        fixture.sign_in(me, first, device, 0, end).await;
    }
    let theirs = fixture
        .sign_in(fixture.other, first, "their-phone", 0, OPEN)
        .await;

    let named = |rows: &[(&str, bool)]| -> Vec<(String, bool)> {
        rows.iter()
            .map(|(name, on)| (name.to_string(), *on))
            .collect()
    };
    let state = fixture.state(me, laptop, Some(true)).await;
    assert_eq!(state["mfa_verified"], true);
    assert_eq!(
        devices(&state),
        named(&[("laptop", true), ("phone", false), ("tablet", false)])
    );
    let row = &state["active_sessions"][0];
    assert_eq!(row["id"], laptop.to_string());
    assert_eq!(row["ip"], "192.0.2.7");
    let signed_in: String = sqlx::query_scalar(
        "SELECT DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%sZ') FROM user_sessions WHERE id = ?",
    )
    .bind(laptop)
    .fetch_one(&fixture.pool)
    .await
    .unwrap();
    assert_eq!(row["created_at"], signed_in);
    let mut fields: Vec<_> = row.as_object().unwrap().keys().cloned().collect();
    fields.sort();
    assert_eq!(
        fields,
        ["created_at", "id", "ip", "is_current", "user_agent"]
    );

    // A request without a sign-in of its own marks none, nor does another person's.
    for session_id in [0, theirs] {
        assert_eq!(
            devices(&fixture.state(me, session_id, Some(true)).await),
            named(&[("phone", false), ("laptop", false), ("tablet", false)])
        );
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_list_is_sent_after_the_code_check() {
    let fixture = Fixture::new().await;
    let me = fixture.me;
    let laptop = fixture
        .sign_in(me, fixture.businesses[0], "laptop", 0, OPEN)
        .await;
    for (verified, count) in [(Some(false), 0), (None, 0), (Some(true), 1)] {
        let state = fixture.state(me, laptop, verified).await;
        assert_eq!(devices(&state).len(), count, "{verified:?}");
        assert_eq!(state["mfa_verified"], count == 1, "{verified:?}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_list_stops_at_one_hundred_and_keeps_this_device() {
    let fixture = Fixture::new().await;
    let me = fixture.me;
    let oldest = fixture
        .sign_in(me, fixture.businesses[0], "oldest", 20, OPEN)
        .await;
    for _ in 0..100 {
        fixture
            .sign_in(me, fixture.businesses[0], "newer", 1, OPEN)
            .await;
    }
    let listed = devices(&fixture.state(me, oldest, Some(true)).await);
    assert_eq!(listed.len(), 100);
    assert_eq!(listed[0], ("oldest".to_string(), true));
}
