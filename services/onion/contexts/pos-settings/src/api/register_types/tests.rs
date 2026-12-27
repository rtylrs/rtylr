use super::*;
use crate::application::{ReviewerDirectory, SettingsRepository};
use crate::domain::Reviewer;
use crate::infrastructure::SqlxSettingsRepository;
use onion_platform::authorization::EffectiveAccess;
use onion_platform::posoperator::SignIn;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct People;
#[async_trait::async_trait]
impl ReviewerDirectory for People {
    async fn approvers(&self, business_id: i64) -> Result<Vec<Reviewer>, String> {
        let people = match business_id {
            1 => vec![(31, "Maya"), (32, "Rana")],
            2 => vec![(41, "Karim")],
            _ => vec![],
        };
        Ok(people
            .into_iter()
            .map(|(user_id, name)| Reviewer {
                user_id,
                name: name.into(),
            })
            .collect())
    }
}

struct Till;
#[async_trait::async_trait]
impl SignIns for Till {
    async fn current(&self, token: &str, business: i64, _: i64) -> sqlx::Result<Option<SignIn>> {
        if token == "history-down" {
            return Err(sqlx::Error::PoolClosed);
        }
        Ok((business == 1 && token == "cashier").then_some(SignIn {
            location: 3,
            terminal: Some(40),
            user: 20,
            roster: 31,
            session_id: None,
            issued_at: 0,
            expires_at: 0,
        }))
    }
}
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

pub(in crate::api) fn member(business: i64, permissions: &[&str]) -> AuthUser {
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

pub(in crate::api) fn service(pool: sqlx::MySqlPool) -> Arc<PosSettingsService> {
    Arc::new(PosSettingsService::new(Arc::new(
        SqlxSettingsRepository::new(pool),
    )))
}

pub(in crate::api) fn offline() -> Arc<PosSettingsService> {
    service(
        sqlx::mysql::MySqlPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(50))
            .connect_lazy("mysql://localhost/unused")
            .unwrap(),
    )
}

pub(in crate::api) async fn call(
    service: &Arc<PosSettingsService>,
    user: &AuthUser,
    path: &str,
    tokens: &[&str],
    body: Option<&str>,
    status: u16,
) -> Value {
    let app = super::super::router(service.clone(), Arc::new(Till), Arc::new(People))
        .layer(axum::middleware::from_fn(
            onion_platform::posoperator::header_middleware,
        ))
        .layer(Extension(user.clone()));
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
        .save_register_types(1, dash_author(&view), &stored)
        .await
        .unwrap();
    let dash = call(&service, &view, TYPES, &[], None, 200).await;
    let till = call(&service, &member(1, &[]), TILL, &["cashier"], None, 200).await;
    let expected = json!({"enabled_types": ["swap", "drop", "expense"]});
    assert_eq!(dash, expected);
    assert_eq!(till, expected);
}

#[tokio::test]
#[ignore = "needs ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_changed_setting_is_named_with_who_changed_it_and_never_its_value() {
    let pool = crate::infrastructure::settings_test_pool().await;
    let service = service(pool.clone());
    let mut owner = member(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let mut admin = member(2, &[]);
    admin.effective_access.as_mut().unwrap().is_admin = true;
    let legacy = "/pos/settings/v1/settings";
    let shop = r#"{"theme":"light","receipt_footer":"Ask for Maya"}"#;
    // Sent twice, and defaults stored for the first time: neither changes anything.
    for body in [r#"{"theme":"dark"}"#, shop, shop, r#"{"theme":"light"}"#] {
        call(&service, &owner, legacy, &["cashier"], Some(body), 200).await;
    }
    call(
        &service,
        &owner,
        TERMS,
        &[],
        Some(r#"{"term_days":30}"#),
        200,
    )
    .await;
    call(
        &service,
        &owner,
        TERMS,
        &[],
        Some(r#"{"term_days":7}"#),
        200,
    )
    .await;
    // Saving the limits already in force changes nothing.
    for limits in [
        r#"{"voids_per_shift":3,"short_close":"5.00","currency":"USD","edits_after_close":true}"#,
        r#"{"voids_per_shift":900,"short_close":"61.25","currency":"USD","edits_after_close":true}"#,
    ] {
        let path = "/hub/business/v1/register-flag-limits";
        call(&service, &owner, path, &[], Some(limits), 200).await;
    }
    for ids in [
        r#"{"reviewer_ids":["32","31"]}"#,
        r#"{"reviewer_ids":["31","32"]}"#,
    ] {
        let path = "/hub/business/v1/register-reviewers";
        call(&service, &owner, path, &[], Some(ids), 200).await;
    }
    let tips = r#"{"features":{"tables":false,"kitchen_display":false,"modifiers":true,"combos":true,"tips":true,"gift_cards":true,"customers":true,"inventory":true,"cash_drawer":true}}"#;
    call(&service, &admin, legacy, &["history-down"], Some(tips), 500).await;
    call(&service, &admin, legacy, &["cashier"], Some(tips), 200).await;
    let types = r#"{"enabled_types":["drop"]}"#;
    call(&service, &admin, TYPES, &[], Some(types), 200).await;

    type Row = (i64, i64, Option<i64>, i64, Option<i64>, Option<i64>, String);
    let lines: Vec<Row> = sqlx::query_as(
        "SELECT business_id,branch_id,terminal_id,employee_id,pos_user_id,recorded_by_user_id,
            CAST(after_state AS CHAR) FROM pos_audit_log WHERE action='device.settings_changed' ORDER BY id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let named: Vec<Value> = lines
        .iter()
        .map(|line| serde_json::from_str(&line.6).unwrap())
        .collect();
    assert_eq!(named[0], json!({"settings": ["theme", "receipt_footer"]}));
    assert_eq!(named[1], json!({"settings": ["tab_term_days"]}));
    assert_eq!(named[2], json!({"settings": ["register_flag_limits"]}));
    assert_eq!(named[3], json!({"settings": ["register_reviewers"]}));
    assert_eq!(
        named.last().unwrap(),
        &json!({"settings": ["register_types"]})
    );
    // The cashier's PIN on the till, the account in Dash; the other business's
    // till cannot pass off this one's employee as its own.
    let who: Vec<_> = lines
        .iter()
        .map(|l| (l.0, l.1, l.2, l.3, l.4, l.5))
        .collect();
    assert_eq!(who[0], (1, 0, Some(40), 20, Some(31), Some(7)));
    assert_eq!(who[1], (1, 0, None, 7, None, Some(7)));
    assert_eq!(who[2..4], [who[1], who[1]]);
    assert!(who[4..]
        .iter()
        .all(|w| *w == (2, 0, None, 7, None, Some(7))));

    // A setting is not changed without its line.
    sqlx::query("ALTER TABLE pos_audit_log DROP COLUMN action")
        .execute(&pool)
        .await
        .unwrap();
    call(&service, &owner, TERMS, &[], Some(TODAY), 500).await;
    let kept = call(&service, &owner, TERMS, &[], None, 200).await;
    assert_eq!(kept, json!({"term_days": 7}));
    let limits = "/hub/business/v1/register-flag-limits";
    let never = r#"{"currency":"USD","edits_after_close":false}"#;
    call(&service, &owner, limits, &[], Some(never), 500).await;
    let kept = call(&service, &owner, limits, &[], None, 200).await;
    assert_eq!(kept["voids_per_shift"], 900);
    let reviewers = "/hub/business/v1/register-reviewers";
    let nobody = r#"{"reviewer_ids":[]}"#;
    call(&service, &owner, reviewers, &[], Some(nobody), 500).await;
    let kept = call(&service, &owner, reviewers, &[], None, 200).await;
    assert_eq!(kept["reviewer_ids"], json!(["31", "32"]));
}

/// Real tables, so that two connections can meet on a row that is not there yet.
#[tokio::test]
#[ignore = "needs ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn two_first_saves_at_once_both_succeed() {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let business = 8_640_000 + i64::from(std::process::id());
    let service = service(pool.clone());
    let mut owner = member(business, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let types = Some(EMPTY);
    tokio::join!(
        call(&service, &owner, TERMS, &[], Some(TODAY), 200),
        call(&service, &owner, TYPES, &[], types, 200),
        call(&service, &owner, TERMS, &[], Some(TODAY), 200),
        call(&service, &owner, TYPES, &[], types, 200),
    );
    let lines: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_audit_log WHERE business_id=?")
        .bind(business)
        .fetch_one(&pool)
        .await
        .unwrap();
    for table in ["pos_audit_log", "pos_business_settings"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(business)
        .execute(&pool)
        .await
        .unwrap();
    }
    assert_eq!(lines, 2);
}

const TERMS: &str = "/hub/business/v1/tab-terms";
const TODAY: &str = r#"{"term_days":0}"#;

#[tokio::test]
async fn tab_terms_require_dash_access_and_an_explicit_whole_number() {
    let service = offline();
    let manager = member(1, &[MANAGE]);
    let denied = member(1, &["pos:register:use"]);
    for body in [None, Some(TODAY)] {
        call(&service, &denied, TERMS, &[], body, 403).await;
        call(&service, &manager, TERMS, &[""], body, 403).await;
        call(
            &service,
            &manager,
            "/hub/business/v1/tab-terms?location_id=1",
            &[],
            body,
            403,
        )
        .await;
        call(&service, &manager, TERMS, &[], body, 500).await;
    }
    call(&service, &member(1, &[VIEW]), TERMS, &[], Some(TODAY), 403).await;
    for invalid in [
        "",
        "null",
        "{}",
        "[]",
        "[0]",
        r#"{"term_days":null}"#,
        r#"{"term_days":"30"}"#,
        r#"{"term_days":false}"#,
        r#"{"term_days":-1}"#,
        r#"{"term_days":366}"#,
        r#"{"term_days":1.5}"#,
        r#"{"term_days":1.0}"#,
        r#"{"term_days":4294967296}"#,
    ] {
        call(&service, &manager, TERMS, &[], Some(invalid), 400).await;
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn tab_terms_survive_legacy_writes_and_stay_out_of_till_settings() {
    let pool = crate::infrastructure::settings_test_pool().await;
    let service = service(pool.clone());
    let mut owner = member(1, &[]);
    owner.effective_access.as_mut().unwrap().is_owner = true;
    let mut admin = member(2, &[]);
    admin.effective_access.as_mut().unwrap().is_admin = true;
    let view = member(1, &[VIEW]);
    let manage = member(1, &[MANAGE]);
    let default = json!({"term_days":30});
    let today = json!({"term_days":0});
    let year = json!({"term_days":365});
    let legacy = "/pos/settings/v1/settings";

    assert_eq!(call(&service, &view, TERMS, &[], None, 200).await, default);
    call(
        &service,
        &owner,
        legacy,
        &[],
        Some(r#"{"business_profile":"restaurant","receipt_footer":"shop"}"#),
        200,
    )
    .await;
    call(&service, &owner, TYPES, &[], Some(EMPTY), 200).await;
    assert_eq!(call(&service, &view, TERMS, &[], None, 200).await, default);
    assert_eq!(
        call(&service, &manage, TERMS, &[], Some(TODAY), 200).await,
        today
    );
    let original = call(&service, &owner, legacy, &[], None, 200).await;
    assert_eq!(original["settings"]["receipt_footer"], "shop");
    assert_eq!(original["settings"]["business_profile"], "restaurant");
    assert!(original["settings"].get("term_days").is_none());
    assert!(original["settings"].get("tab_term_days").is_none());
    assert_eq!(
        call(&service, &owner, TYPES, &[], None, 200).await,
        json!({"enabled_types":[]})
    );
    call(
        &service,
        &owner,
        legacy,
        &[],
        Some(r#"{"theme":"light","tab_term_days":17}"#),
        200,
    )
    .await;
    call(
        &service,
        &manage,
        TYPES,
        &[],
        Some(r#"{"enabled_types":["drop"]}"#),
        200,
    )
    .await;
    assert_eq!(call(&service, &view, TERMS, &[], None, 200).await, today);
    assert_eq!(call(&service, &admin, TERMS, &[], None, 200).await, default);
    assert_eq!(
        call(
            &service,
            &admin,
            TERMS,
            &[],
            Some(r#"{"term_days":365}"#),
            200
        )
        .await,
        year
    );
    assert_eq!(call(&service, &admin, TERMS, &[], None, 200).await, year);
    assert_eq!(call(&service, &manage, TERMS, &[], None, 200).await, today);
    let fresh = call(&service, &admin, legacy, &[], None, 200).await;
    assert_eq!(fresh["settings"]["features"]["inventory"], true);
    assert_eq!(fresh["settings"]["business_profile"], "retail");
}
