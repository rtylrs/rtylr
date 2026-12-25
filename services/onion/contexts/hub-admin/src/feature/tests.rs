use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::EffectiveAccess;
use onion_platform::backplane::Backplane;
use serde_json::{json, Value};
use sqlx::MySqlPool;
use tower::ServiceExt;

const FEATURES: &str = "/hub/feature/v1/features";
const BUSINESS: i64 = 42;

/// `HubAdmin::new` needs a tenant resolver for its other services. The flag routes never ask it.
struct OneBusiness;

impl onion_platform::tenant::TenantResolver for OneBusiness {
    fn resolve_business_id<'a, 'b>(
        &'a self,
        _business_id: i64,
        _user_id: i64,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<i64, String>> + Send + 'b>>
    where
        'a: 'b,
        Self: 'b,
    {
        Box::pin(async { Ok(BUSINESS) })
    }
}

fn app(pool: MySqlPool, user: Option<AuthUser>) -> Router {
    let router = crate::api::HubAdmin::new(
        pool,
        Arc::new(Backplane::from_env().unwrap()),
        Arc::new(OneBusiness),
        String::new(),
    )
    .router();
    match user {
        Some(user) => router.layer(Extension(user)),
        None => router,
    }
}

fn person(access: EffectiveAccess) -> AuthUser {
    AuthUser {
        user_id: 7,
        business_id: BUSINESS,
        effective_access: Some(access),
        ..Default::default()
    }
}

async fn call(app: &Router, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(format!("{FEATURES}{path}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

#[tokio::test]
async fn only_console_admins_manage_flags() {
    let flag = json!({ "key": "app.test", "enabled": true, "rollout_percentage": 100 });
    let target = json!({ "feature_key": "app.test", "owner_id": "7", "enabled": true });
    let rule =
        json!({ "id": "1", "feature_key": "app.test", "enabled": true, "rollout_percentage": 100 });
    let routes = [
        (Method::GET, "/admin/flags", Value::Null),
        (Method::PUT, "/admin/flags", flag),
        (Method::DELETE, "/admin/flags/app.test", Value::Null),
        (
            Method::GET,
            "/admin/targets?feature_key=app.test",
            Value::Null,
        ),
        (Method::PUT, "/admin/targets", target),
        (Method::DELETE, "/admin/targets/app.test/7", Value::Null),
        (
            Method::GET,
            "/admin/rules?feature_key=app.test",
            Value::Null,
        ),
        (Method::POST, "/admin/rules", rule.clone()),
        (Method::PUT, "/admin/rules", rule),
        (Method::DELETE, "/admin/rules/1", Value::Null),
    ];
    let owner = person(EffectiveAccess {
        is_owner: true,
        ..Default::default()
    });
    let admin = person(EffectiveAccess {
        is_admin: true,
        ..Default::default()
    });
    assert!(owner.is_business_admin() && admin.is_business_admin());
    let member = person(EffectiveAccess::default());
    // Nothing listens here, so a request that gets past the check answers 500.
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy("mysql://nobody@127.0.0.1:1/none")
        .unwrap();
    let console_admin = AuthUser {
        is_console_admin: true,
        ..person(EffectiveAccess::default())
    };
    let mut wrong = Vec::new();
    for (who, user, expected) in [
        (
            "console admin",
            Some(console_admin),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
        ("owner", Some(owner), StatusCode::FORBIDDEN),
        ("admin", Some(admin), StatusCode::FORBIDDEN),
        ("member", Some(member), StatusCode::FORBIDDEN),
        ("nobody", None, StatusCode::FORBIDDEN),
    ] {
        let app = app(pool.clone(), user);
        for (method, path, body) in &routes {
            let (status, _) = call(&app, method.clone(), path, body.clone()).await;
            if status != expected {
                wrong.push(format!("{who} {method} {path}: {status}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[tokio::test]
#[ignore = "requires MySQL"]
async fn a_console_admin_manages_flags_targets_and_rules() {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let pool = MySqlPool::connect(&url).await.unwrap();
    let member = app(pool.clone(), Some(person(EffectiveAccess::default())));
    let visitor = app(pool.clone(), None);
    let app = app(
        pool,
        Some(AuthUser {
            is_console_admin: true,
            ..person(EffectiveAccess::default())
        }),
    );
    let key = format!("test.{}", uuid::Uuid::new_v4());
    let ok = |(status, body): (StatusCode, Value)| {
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    };
    let has_flag = |body: Value| {
        body["flags"]
            .as_array()
            .is_some_and(|flags| flags.iter().any(|flag| flag["key"] == key.as_str()))
    };
    let targets = format!("/admin/targets?feature_key={key}");
    let rules = format!("/admin/rules?feature_key={key}");

    let flag = json!({ "key": key, "enabled": true, "rollout_percentage": 0 });
    ok(call(&app, Method::PUT, "/admin/flags", flag).await);
    assert!(has_flag(ok(call(
        &app,
        Method::GET,
        "/admin/flags",
        Value::Null
    )
    .await)));

    // The target's user belongs to no business the caller manages.
    let target = json!({ "feature_key": key, "owner_id": "987654321", "enabled": true });
    ok(call(&app, Method::PUT, "/admin/targets", target).await);
    let listed = ok(call(&app, Method::GET, &targets, Value::Null).await);
    assert_eq!(listed["targets"].as_array().map(Vec::len), Some(1));
    ok(call(
        &app,
        Method::DELETE,
        &format!("/admin/targets/{key}/987654321"),
        Value::Null,
    )
    .await);
    let listed = ok(call(&app, Method::GET, &targets, Value::Null).await);
    assert_eq!(listed["targets"].as_array().map_or(0, Vec::len), 0);

    let rule = json!({ "feature_key": key, "enabled": true, "rollout_percentage": 100 });
    let created = ok(call(&app, Method::POST, "/admin/rules", rule).await);
    let id = created["rule_id"].as_str().unwrap();
    // Everyone still reads which features are on.
    for (reader, path) in [(&member, "/me"), (&visitor, "")] {
        let read = ok(call(reader, Method::POST, path, json!({})).await);
        assert_eq!(read["features"][&key]["enabled"], true, "{path}: {read}");
    }
    let rule = json!({ "id": id, "enabled": true, "rollout_percentage": 25 });
    ok(call(&app, Method::PUT, "/admin/rules", rule).await);
    let listed = ok(call(&app, Method::GET, &rules, Value::Null).await);
    assert_eq!(listed["rules"][0]["rollout_percentage"], 25);
    ok(call(
        &app,
        Method::DELETE,
        &format!("/admin/rules/{id}"),
        Value::Null,
    )
    .await);
    let listed = ok(call(&app, Method::GET, &rules, Value::Null).await);
    assert_eq!(listed["rules"].as_array().map_or(0, Vec::len), 0);

    ok(call(
        &app,
        Method::DELETE,
        &format!("/admin/flags/{key}"),
        Value::Null,
    )
    .await);
    assert!(!has_flag(ok(call(
        &app,
        Method::GET,
        "/admin/flags",
        Value::Null
    )
    .await)));
}
