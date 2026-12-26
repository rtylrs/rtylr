//! Asking for an app through the real sign-in check.

use super::*;
use axum::body::Body;
use axum::middleware::from_fn_with_state;
use axum::Router;
use onion_hub_admin::team::domain::AppRoleAssignmentInput;
use onion_hub_admin::team::{TeamRepository, TeamService};
use onion_identity::infrastructure::IdentityRepository;
use onion_platform::backplane::Backplane;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPool;
use std::collections::HashMap;
use std::time::Duration;
use tower::ServiceExt;

const REQUESTS: &str = "/hub/team/access/v1/requests";

struct Business {
    id: i64,
    people: HashMap<&'static str, i64>,
}

struct Fixture {
    pool: MySqlPool,
    identity: Arc<IdentityService>,
    app: Router,
}

async fn insert(pool: &MySqlPool, sql: String) -> i64 {
    sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id() as i64
}

async fn person(pool: &MySqlPool, business: i64, name: &str) -> i64 {
    let user = insert(
        pool,
        format!(
            "INSERT INTO users (email, password_hash, full_name, business_id) \
             VALUES ('asks-{name}-{business}@example.invalid', '', '{name}', {business})"
        ),
    )
    .await;
    insert(
        pool,
        format!(
            "INSERT INTO user_provisioning_states (user_id, business_id, mode, state, email_verified) \
             VALUES ({user}, {business}, 'direct_credentials', 'active', TRUE)"
        ),
    )
    .await;
    user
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
        let service = Arc::new(TeamService {
            repo: TeamRepository::new(pool.clone()),
            backplane: Arc::new(Backplane::from_env().unwrap()),
            tenant: identity.clone(),
            auth_app_url: String::new(),
        });
        let app = onion_hub_admin::team::router(service)
            .layer(from_fn_with_state(identity.clone(), auth_middleware));
        Self {
            pool,
            identity,
            app,
        }
    }

    /// An owner, an admin, a member with the CRM role, a member without any app
    /// and a removed member, who stays signed in through another business.
    async fn business(&self) -> Business {
        let pool = &self.pool;
        let id = insert(
            pool,
            "INSERT INTO businesses (name, owner_id) VALUES (CONCAT('App requests ', UUID()), 0)"
                .into(),
        )
        .await;
        let owner = person(pool, id, "owner").await;
        sqlx::query("UPDATE businesses SET owner_id = ? WHERE id = ?")
            .bind(owner)
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        let crm_role: i64 = sqlx::query_scalar(
            "SELECT id FROM authorization_roles WHERE business_id = 0 AND role_key = 'crm.manager'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let team = TeamRepository::new(pool.clone());
        let mut people = HashMap::from([("owner", owner)]);
        for (name, member_type) in [
            ("admin", "admin"),
            ("sales", "member"),
            ("plain", "member"),
            ("removed", "member"),
        ] {
            let user = person(pool, id, name).await;
            let (apps, roles) = if name == "sales" {
                (
                    vec!["crm".to_string()],
                    vec![AppRoleAssignmentInput {
                        app_id: "crm".into(),
                        role_ids: vec![crm_role],
                        source: "explicit".into(),
                        status: "active".into(),
                        ..Default::default()
                    }],
                )
            } else {
                (vec![], vec![])
            };
            team.upsert_normalized_authorization(
                id,
                owner,
                user,
                &apps,
                member_type,
                "active",
                &roles,
                &[],
            )
            .await
            .unwrap();
            people.insert(name, user);
        }
        let removed = people["removed"];
        let elsewhere = insert(
            pool,
            format!(
                "INSERT INTO businesses (name, owner_id) \
                 VALUES (CONCAT('App requests ', UUID()), {owner})"
            ),
        )
        .await;
        insert(
            pool,
            format!(
                "INSERT INTO authorization_business_members (business_id, user_id, member_type, status) \
                 VALUES ({elsewhere}, {removed}, 'member', 'active')"
            ),
        )
        .await;
        team.revoke_business_user_permissions(id, removed)
            .await
            .unwrap();
        Business { id, people }
    }

    async fn call(
        &self,
        business: &Business,
        name: &str,
        method: Method,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let token = self
            .identity
            .generate_token(business.people[name])
            .await
            .unwrap();
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header("X-Business-Id", business.id.to_string())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        self.send(request).await
    }

    async fn ask(&self, business: &Business, name: &str, app: &str) -> StatusCode {
        self.call(business, name, Method::POST, REQUESTS, asking_for(app))
            .await
            .0
    }

    async fn send(&self, request: Request) -> (StatusCode, Value) {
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

    async fn grant(
        &self,
        business: &Business,
        request: i64,
        name: &str,
        app: &str,
    ) -> (StatusCode, Value) {
        self.call(
            business,
            "owner",
            Method::POST,
            &format!("{REQUESTS}/{request}/approve"),
            json!({ "user_id": business.people[name].to_string(), "app": app }),
        )
        .await
    }

    async fn remove(&self, business: &Business, name: &str) {
        let member = format!("/hub/team/members/v1/members/{}", business.people[name]);
        let (status, body) = self
            .call(business, "owner", Method::DELETE, &member, Value::Null)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    /// The person's latest request here and what became of it.
    async fn request(&self, business: &Business, name: &str) -> (i64, String) {
        sqlx::query_as(
            "SELECT id, status FROM access_requests WHERE business_id = ? AND user_id = ? \
             ORDER BY id DESC LIMIT 1",
        )
        .bind(business.id)
        .bind(business.people[name])
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Membership status and version, and the apps the person holds.
    async fn membership(&self, business: &Business, name: &str) -> (String, i64, Vec<String>) {
        let (status, version) = sqlx::query_as(
            "SELECT status, CAST(authorization_version AS SIGNED) \
             FROM authorization_business_members WHERE business_id = ? AND user_id = ?",
        )
        .bind(business.id)
        .bind(business.people[name])
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let apps = sqlx::query_scalar(
            "SELECT app_id FROM authorization_license_assignments \
             WHERE business_id = ? AND user_id = ? AND status = 'active' ORDER BY app_id",
        )
        .bind(business.id)
        .bind(business.people[name])
        .fetch_all(&self.pool)
        .await
        .unwrap();
        (status, version, apps)
    }

    async fn set_membership(&self, business: &Business, name: &str, status: &str) {
        sqlx::query(
            "UPDATE authorization_business_members SET status = ? \
             WHERE business_id = ? AND user_id = ?",
        )
        .bind(status)
        .bind(business.id)
        .bind(business.people[name])
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// Granting leaves the person as they were and takes the waiting request off the list.
    async fn assert_refused(&self, business: &Business, name: &str, app: &str) {
        let before = self.membership(business, name).await;
        let (request, waiting) = self.request(business, name).await;
        assert_eq!(waiting, "pending", "{name}");
        let (status, body) = self.grant(business, request, name, app).await;
        assert_eq!(status, StatusCode::CONFLICT, "{name} {body}");
        assert_eq!(body["code"], "member_inactive", "{name} {body}");
        assert_eq!(self.membership(business, name).await, before, "{name}");
        assert_eq!(
            self.request(business, name).await,
            (request, "rejected".to_string()),
            "{name}"
        );
    }

    /// Who has asked for what, and who was told about it.
    async fn recorded(&self, business: &Business) -> (Vec<(i64, String)>, Vec<i64>) {
        let requests = sqlx::query_as(
            "SELECT user_id, app FROM access_requests WHERE business_id = ? ORDER BY user_id, app",
        )
        .bind(business.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let told = sqlx::query_scalar(
            "SELECT DISTINCT user_id FROM hub_notifications WHERE business_id = ? ORDER BY user_id",
        )
        .bind(business.id)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        (requests, told)
    }
}

fn asking_for(app: &str) -> Value {
    json!({ "app": app, "role_ids": [], "scopes": [] })
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn any_member_can_ask_their_own_business_for_an_app() {
    let fixture = Fixture::new().await;
    let first = fixture.business().await;
    let second = fixture.business().await;

    for name in ["owner", "admin", "sales", "plain"] {
        assert_eq!(
            fixture.ask(&first, name, "hr").await,
            StatusCode::OK,
            "{name}"
        );
    }
    // Asking twice keeps one request.
    assert_eq!(fixture.ask(&first, "plain", "hr").await, StatusCode::OK);

    let mut asked: Vec<(i64, String)> = ["owner", "admin", "sales", "plain"]
        .map(|name| (first.people[name], "hr".to_string()))
        .into();
    asked.sort();
    let mut managers = vec![first.people["owner"], first.people["admin"]];
    managers.sort();
    assert_eq!(fixture.recorded(&first).await, (asked, managers));
    assert_eq!(fixture.recorded(&second).await, (vec![], vec![]));

    for (business, count) in [(&first, 4), (&second, 0)] {
        let (status, body) = fixture
            .call(business, "owner", Method::GET, REQUESTS, Value::Null)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let listed = body["requests"].as_array().map_or(0, Vec::len);
        assert_eq!(listed, count, "{body}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_member_who_can_ask_still_cannot_manage_the_team() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;
    let plain = business.people["plain"];
    assert_eq!(fixture.ask(&business, "plain", "hr").await, StatusCode::OK);
    let request: i64 = sqlx::query_scalar("SELECT id FROM access_requests WHERE business_id = ?")
        .bind(business.id)
        .fetch_one(&fixture.pool)
        .await
        .unwrap();

    let approval = json!({ "user_id": plain.to_string(), "app": "hr" });
    for name in ["plain", "sales"] {
        for (method, uri, body) in [
            (Method::GET, REQUESTS.to_string(), Value::Null),
            (
                Method::POST,
                format!("{REQUESTS}/{request}/approve"),
                approval.clone(),
            ),
            (
                Method::POST,
                format!("{REQUESTS}/{request}/reject"),
                approval.clone(),
            ),
            (
                Method::POST,
                "/hub/team/groups/v1/groups".to_string(),
                json!({ "name": "Mine" }),
            ),
            (
                Method::POST,
                "/hub/team/invitations/v1/invitations".to_string(),
                json!({ "email": "friend@example.invalid" }),
            ),
            (
                Method::PUT,
                format!("/hub/team/permissions/v1/permissions/{plain}"),
                json!({ "member_type": "admin" }),
            ),
            (
                Method::DELETE,
                format!("/hub/team/members/v1/members/{}", business.people["admin"]),
                Value::Null,
            ),
        ] {
            let (status, _) = fixture
                .call(&business, name, method.clone(), &uri, body)
                .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{name} {method} {uri}");
        }
    }

    let (status, body) = fixture
        .call(
            &business,
            "admin",
            Method::POST,
            &format!("{REQUESTS}/{request}/approve"),
            approval,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn only_known_apps_can_be_asked_for() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;
    for app in [
        "",
        " ",
        "HR",
        "hr ",
        "hub",
        "dash",
        "payroll",
        "your password: https://example.invalid",
    ] {
        assert_eq!(
            fixture.ask(&business, "plain", app).await,
            StatusCode::BAD_REQUEST,
            "{app:?}"
        );
    }
    assert_eq!(fixture.recorded(&business).await, (vec![], vec![]));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn people_outside_the_business_cannot_ask() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;
    assert_eq!(
        fixture.ask(&business, "removed", "hr").await,
        StatusCode::FORBIDDEN
    );
    let signed_out = Request::builder()
        .method(Method::POST)
        .uri(REQUESTS)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(asking_for("hr").to_string()))
        .unwrap();
    assert_eq!(fixture.send(signed_out).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(fixture.recorded(&business).await, (vec![], vec![]));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn granting_an_app_does_not_bring_a_removed_person_back() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;
    let other = fixture.business().await;
    for (business, name) in [
        (&business, "plain"),
        (&business, "admin"),
        (&business, "sales"),
        (&other, "plain"),
    ] {
        assert_eq!(fixture.ask(business, name, "hr").await, StatusCode::OK);
    }
    for name in ["plain", "admin"] {
        fixture.remove(&business, name).await;
        assert_eq!(fixture.membership(&business, name).await.0, "revoked");
        fixture.assert_refused(&business, name, "hr").await;
    }

    // The same when they still hold the app they asked for.
    assert_eq!(fixture.ask(&business, "sales", "crm").await, StatusCode::OK);
    fixture.set_membership(&business, "sales", "revoked").await;
    assert_eq!(fixture.membership(&business, "sales").await.2, ["crm"]);
    fixture.assert_refused(&business, "sales", "crm").await;

    // Someone who comes back can ask again. Invited and not accepted is not enough.
    fixture.set_membership(&business, "plain", "active").await;
    assert_eq!(fixture.ask(&business, "plain", "hr").await, StatusCode::OK);
    fixture.set_membership(&business, "plain", "pending").await;
    fixture.assert_refused(&business, "plain", "hr").await;

    let (_, listed) = fixture
        .call(&business, "owner", Method::GET, REQUESTS, Value::Null)
        .await;
    let listed = listed["requests"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(fixture.request(&other, "plain").await.1, "pending");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_active_member_is_granted_the_app() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;

    assert_eq!(fixture.ask(&business, "sales", "hr").await, StatusCode::OK);
    let (request, _) = fixture.request(&business, "sales").await;
    let (status, body) = fixture.grant(&business, request, "sales", "hr").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let granted = fixture.membership(&business, "sales").await;
    assert_eq!(
        (granted.0.as_str(), &granted.2[..]),
        ("active", &["crm".to_string(), "hr".to_string()][..])
    );
    assert_eq!(fixture.request(&business, "sales").await.1, "approved");

    // Asking for an app they already have changes nothing but the request.
    assert_eq!(fixture.ask(&business, "sales", "crm").await, StatusCode::OK);
    let (request, _) = fixture.request(&business, "sales").await;
    let (status, body) = fixture.grant(&business, request, "sales", "crm").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(fixture.membership(&business, "sales").await, granted);
    assert_eq!(fixture.request(&business, "sales").await.1, "approved");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn someone_removed_while_the_app_is_granted_stays_removed() {
    let fixture = Fixture::new().await;
    let business = fixture.business().await;
    assert_eq!(fixture.ask(&business, "plain", "hr").await, StatusCode::OK);
    let (request, _) = fixture.request(&business, "plain").await;

    // The removal is written but not finished when the grant arrives.
    let mut removal = fixture.pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE authorization_business_members SET status = 'revoked' \
         WHERE business_id = ? AND user_id = ?",
    )
    .bind(business.id)
    .bind(business.people["plain"])
    .execute(&mut *removal)
    .await
    .unwrap();
    let finish = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        removal.commit().await.unwrap();
    };
    let ((status, body), ()) =
        tokio::join!(fixture.grant(&business, request, "plain", "hr"), finish);

    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (status, _, apps) = fixture.membership(&business, "plain").await;
    assert_eq!((status.as_str(), apps), ("revoked", vec![]));
    assert_eq!(fixture.request(&business, "plain").await.1, "rejected");
}
