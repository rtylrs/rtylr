use super::*;
use crate::application::SettingsRepository;
use crate::infrastructure::SqlxSettingsRepository;
use onion_platform::authorization::EffectiveAccess;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Till;
#[async_trait::async_trait]
impl RegisterAccess for Till {
    async fn authorize(
        &self,
        user: &AuthUser,
        location: i64,
        request: Request,
    ) -> Result<(), Response> {
        let token = request
            .headers()
            .get(TOKEN)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default();
        // Exercise the device fallback that the settings route must prevent.
        if token.trim().is_empty() && user.is_business_admin()
            || user.business_id == 1 && location == 3 && token == "cashier"
        {
            Ok(())
        } else {
            Err(denied())
        }
    }
}

fn member(business: i64, permissions: &[&str]) -> AuthUser {
    AuthUser {
        business_id: business,
        user_id: 7,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            dash_permissions: permissions.iter().map(|id| id.to_string()).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn service(pool: sqlx::MySqlPool) -> Arc<PosSettingsService> {
    Arc::new(PosSettingsService::new(Arc::new(
        SqlxSettingsRepository::new(pool),
    )))
}

fn offline() -> Arc<PosSettingsService> {
    service(
        sqlx::mysql::MySqlPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(50))
            .connect_lazy("mysql://localhost/unused")
            .unwrap(),
    )
}

async fn call(
    service: &Arc<PosSettingsService>,
    user: &AuthUser,
    path: &str,
    tokens: &[&str],
    body: Option<&str>,
    status: u16,
) -> Value {
    let app = super::super::router(service.clone(), Arc::new(Till)).layer(Extension(user.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let method = if body.is_some() { "PUT" } else { "GET" };
    let body = body.unwrap_or_default();
    let headers = tokens
        .iter()
        .map(|value| format!("{TOKEN}: {value}\r\n"))
        .collect::<String>();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
         {headers}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).await.unwrap();
    server.abort();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{method} {path}: {response}"
    );
    if status != 200 {
        return Value::Null;
    }
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

const TYPES: &str = "/hub/business/v1/register-types";
const TILL: &str = "/pos/settings/v1/register-types?location_id=3";
const EMPTY: &str = r#"{"enabled_types":[]}"#;

#[tokio::test]
async fn dash_permissions_and_till_credentials_are_separate() {
    let service = offline();
    for user in [member(1, &[]), member(1, &["pos:cash:approve"])] {
        call(&service, &user, TYPES, &[], None, 403).await;
        call(&service, &user, TYPES, &[], Some(EMPTY), 403).await;
    }
    call(&service, &member(1, &[VIEW]), TYPES, &[], Some(EMPTY), 403).await;
    let mut owner = member(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    for tokens in [&[][..], &[" "], &["cashier", "another"], &["invalid"]] {
        call(&service, &owner, TILL, tokens, None, 403).await;
    }
    call(&service, &owner, TYPES, &["cashier"], None, 403).await;
    call(&service, &owner, TYPES, &["cashier"], Some(EMPTY), 403).await;
    call(&service, &owner, TILL, &[], Some(EMPTY), 405).await;
    let scoped = "/hub/business/v1/register-types?location_id=3";
    call(&service, &owner, scoped, &[], Some(EMPTY), 403).await;
    call(&service, &owner, scoped, &[], None, 403).await;
    call(
        &service,
        &owner,
        "/pos/settings/v1/register-types",
        &["cashier"],
        None,
        400,
    )
    .await;
    call(
        &service,
        &owner,
        "/pos/settings/v1/register-types?location_id=4",
        &["cashier"],
        None,
        403,
    )
    .await;
    call(&service, &member(2, &[]), TILL, &["cashier"], None, 403).await;
    call(
        &service,
        &owner,
        "/pos/settings/v1/register-types?location_id=0",
        &["cashier"],
        None,
        400,
    )
    .await;
}

#[tokio::test]
async fn invalid_or_absent_selections_cannot_clear_existing_settings() {
    let service = offline();
    for body in [
        "",
        "null",
        "{}",
        r#"{"enabled_types":null}"#,
        r#"{"enabled_types":"cash_in"}"#,
        r#"{"enabled_types":[1]}"#,
        r#"{"enabled_types":["expense","unknown"]}"#,
        r#"{"enabled_types":["drop","drop"]}"#,
    ] {
        call(&service, &member(1, &[MANAGE]), TYPES, &[], Some(body), 400).await;
    }
}

#[tokio::test]
#[ignore = "needs ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn settings_round_trip_across_legacy_and_till_routes() {
    let pool = crate::infrastructure::settings_test_pool().await;
    let service = service(pool.clone());
    let mut owner = member(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let mut admin = member(2, &[]);
    admin.effective_access.as_mut().unwrap().is_admin = true;
    let view = member(1, &[VIEW]);
    let manage = member(1, &[MANAGE]);
    let defaults = json!({"enabled_types": [
        "expense", "paid_out", "cash_in", "drop", "top_up", "swap", "float",
        "customer_payment", "customer_deposit"
    ]});
    assert_eq!(call(&service, &view, TYPES, &[], None, 200).await, defaults);
    let saved = call(
        &service,
        &owner,
        "/pos/settings/v1/settings",
        &[],
        Some(r#"{"business_profile":"restaurant","receipt_footer":"shop one"}"#),
        200,
    )
    .await;
    assert_eq!(call(&service, &view, TYPES, &[], None, 200).await, defaults);
    let subset = json!({"enabled_types":["expense","staff_cash"]});
    assert_eq!(
        call(
            &service,
            &manage,
            TYPES,
            &[],
            Some(r#"{"business_id":2,"enabled_types":["expense","staff_cash"]}"#),
            200
        )
        .await,
        subset
    );
    let legacy = call(
        &service,
        &owner,
        "/pos/settings/v1/settings",
        &[],
        None,
        200,
    )
    .await;
    for field in ["business_profile", "receipt_footer", "features", "theme"] {
        assert_eq!(legacy["settings"][field], saved["settings"][field]);
    }
    assert_eq!(legacy["settings"]["receipt_footer"], "shop one");
    call(
        &service,
        &owner,
        "/pos/settings/v1/settings",
        &[],
        Some(r#"{"theme":"light","enabled_types":[],"register_types":[]}"#),
        200,
    )
    .await;
    assert_eq!(
        call(&service, &member(1, &[]), TILL, &["cashier"], None, 200).await,
        subset
    );
    assert_eq!(
        call(&service, &admin, TYPES, &[], None, 200).await,
        defaults
    );
    let empty = json!({"enabled_types":[]});
    assert_eq!(
        call(&service, &admin, TYPES, &[], Some(EMPTY), 200).await,
        empty
    );
    assert_eq!(call(&service, &admin, TYPES, &[], None, 200).await, empty);
    let legacy = call(
        &service,
        &admin,
        "/pos/settings/v1/settings",
        &[],
        None,
        200,
    )
    .await;
    assert_eq!(legacy["settings"]["business_profile"], "retail");
    assert_eq!(legacy["settings"]["features"]["inventory"], true);
    assert_eq!(call(&service, &manage, TYPES, &[], None, 200).await, subset);
    assert_eq!(
        call(&service, &owner, TYPES, &[], Some(EMPTY), 200).await,
        empty
    );
    call(
        &service,
        &owner,
        "/pos/settings/v1/settings",
        &[],
        Some(r#"{"theme":"dark"}"#),
        200,
    )
    .await;
    assert_eq!(call(&service, &view, TYPES, &[], None, 200).await, empty);

    // Simulate a row written outside the validated API.
    let stored = ["swap", "future_type", "drop", "swap", "expense", "drop"]
        .repeat(5)
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    SqlxSettingsRepository::new(pool)
        .save_register_types(1, &stored)
        .await
        .unwrap();
    let dash = call(&service, &view, TYPES, &[], None, 200).await;
    let till = call(&service, &member(1, &[]), TILL, &["cashier"], None, 200).await;
    let expected = json!({"enabled_types": ["swap", "drop", "expense"]});
    assert_eq!(dash, expected);
    assert_eq!(till, expected);
}
