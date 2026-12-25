//! The default tax rate: the rate new invoice lines start with, read by
//! Finance settings. A business has at most one, and the Tax page sets it.
use super::*;
use crate::infrastructure::Store;
use axum::body::Body;
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess},
    backplane::Backplane,
    tenant::TenantResolver,
};
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

// Each test has its own businesses: the tests run at the same time.
const MAIN: i64 = 93201;
const OTHER: i64 = 93202;
const RACE_NEW: i64 = 93203;
const RACE_SWITCH: i64 = 93204;
const REFUSED: i64 = 93205;
/// Never inserted into `businesses`.
const NO_ROW: i64 = 93206;

fn user(business_id: i64, finance: &[&str]) -> AuthUser {
    AuthUser {
        user_id: 9,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            apps: vec![EffectiveAppAccess {
                app_id: APP_FINANCE.into(),
                licensed: true,
                has_access: true,
                permissions: finance.iter().map(|p| (*p).into()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn manager(business_id: i64) -> AuthUser {
    user(business_id, &[TAX])
}

async fn setup(businesses: &[i64]) -> (MySqlPool, Arc<Reports>) {
    let pool = MySqlPoolOptions::new()
        .max_connections(12)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let ids = businesses
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let rows = businesses
        .iter()
        .map(|b| format!("({b},'Tax default {b}',{b},'USD',TRUE)"))
        .collect::<Vec<_>>()
        .join(",");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM finance_tax_config WHERE business_id IN ({ids});
         DELETE FROM businesses WHERE id IN ({ids});
         INSERT INTO businesses (id,name,owner_id,currency,is_active) VALUES {rows};"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let backplane = Arc::new(Backplane::from_env().unwrap());
    let tenant: Arc<dyn TenantResolver> = Arc::new(TestTenant);
    let reports = Arc::new(Reports {
        ledger: Arc::new(onion_finance_accounts::application::Accounts {
            store: onion_finance_accounts::infrastructure::Store(pool.clone()),
            backplane: backplane.clone(),
            tenant: tenant.clone(),
        }),
        tenant,
        backplane,
        store: Store(pool.clone()),
    });
    (pool, reports)
}

async fn read(response: Response) -> (StatusCode, Value) {
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn add(s: &Arc<Reports>, u: AuthUser, body: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    read(
        create_tax(State(s.clone()), Extension(u), req)
            .await
            .unwrap_or_else(|r| r),
    )
    .await
}

async fn add_rate(s: &Arc<Reports>, b: i64, name: &str, rate: f64, default: bool) -> i64 {
    let (status, json) = add(
        s,
        manager(b),
        json!({"name": name, "rate": rate, "type": "vat", "is_default": default}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "add {name}: {json}");
    json["config"]["id"]
        .as_str()
        .map(|id| id.parse().unwrap())
        .or_else(|| json["config"]["id"].as_i64())
        .unwrap()
}

async fn make_default(s: &Arc<Reports>, u: AuthUser, id: i64) -> (StatusCode, Value) {
    read(
        set_default_tax(State(s.clone()), Extension(u), Path(id.to_string()))
            .await
            .unwrap_or_else(|r| r),
    )
    .await
}

/// The business's rates as (name, is_default, is_active), by name.
async fn rates(pool: &MySqlPool, b: i64) -> Vec<(String, bool, bool)> {
    sqlx::query_as(
        "SELECT name, COALESCE(is_default,FALSE), COALESCE(is_active,TRUE) \
         FROM finance_tax_config WHERE business_id=? ORDER BY name",
    )
    .bind(b)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn defaults(pool: &MySqlPool, b: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM finance_tax_config WHERE business_id=? AND is_default=TRUE",
    )
    .bind(b)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_tax_page_keeps_exactly_one_default_rate_per_business() {
    let _guard = crate::infrastructure::TAX_FIXTURE.lock().await;
    let (pool, s) = setup(&[MAIN, OTHER]).await;

    // Adding rates that are not the default leaves the business without one.
    let vat = add_rate(&s, MAIN, "VAT", 11.0, false).await;
    let reduced = add_rate(&s, MAIN, "Reduced", 5.0, false).await;
    assert_eq!(defaults(&pool, MAIN).await, 0);

    // Making a rate the default.
    let (status, json) = make_default(&s, manager(MAIN), vat).await;
    assert_eq!(status, StatusCode::OK, "{json}");
    assert_eq!(json["config"]["name"], "VAT");
    assert_eq!(json["config"]["is_default"], true);
    // Making it the default again changes nothing.
    assert_eq!(make_default(&s, manager(MAIN), vat).await.0, StatusCode::OK);

    // Switching the default to another rate.
    assert_eq!(
        make_default(&s, manager(MAIN), reduced).await.0,
        StatusCode::OK
    );
    assert_eq!(
        rates(&pool, MAIN).await,
        vec![("Reduced".into(), true, true), ("VAT".into(), false, true)]
    );

    // A rate added as the default takes over.
    add_rate(&s, MAIN, "Standard", 15.0, true).await;
    assert_eq!(
        rates(&pool, MAIN).await,
        vec![
            ("Reduced".into(), false, true),
            ("Standard".into(), true, true),
            ("VAT".into(), false, true),
        ]
    );

    // Finance settings only read an active default, so the list does not show
    // a switched-off default as one either.
    sqlx::query("UPDATE finance_tax_config SET is_active=FALSE WHERE business_id=?")
        .bind(MAIN)
        .execute(&pool)
        .await
        .unwrap();
    let listed = s.store.taxes(MAIN).await.unwrap();
    assert!(listed.iter().all(|r| !r.is_default));
    // A switched-off rate made the default is switched back on.
    assert_eq!(make_default(&s, manager(MAIN), vat).await.0, StatusCode::OK);
    assert!(rates(&pool, MAIN)
        .await
        .contains(&("VAT".into(), true, true)));

    // Another business's rate is not found, and nothing changes there or here.
    let elsewhere = add_rate(&s, OTHER, "Elsewhere", 7.0, true).await;
    assert_eq!(
        make_default(&s, manager(MAIN), elsewhere).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        rates(&pool, OTHER).await,
        vec![("Elsewhere".into(), true, true)]
    );
    assert_eq!(defaults(&pool, MAIN).await, 1);

    // Someone who can only read Finance cannot change the default.
    let reader = user(MAIN, &["finance:reports:view"]);
    assert_eq!(
        make_default(&s, reader.clone(), reduced).await.0,
        StatusCode::FORBIDDEN
    );
    let (status, _) = add(
        &s,
        reader,
        json!({"name": "Sneaky", "rate": 1, "type": "vat", "is_default": true}),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(rates(&pool, MAIN)
        .await
        .contains(&("VAT".into(), true, true)));
    assert_eq!(
        make_default(&s, manager(MAIN), 0).await.0,
        StatusCode::BAD_REQUEST
    );

    // A business without a row has nothing to lock, so it is not found.
    assert_eq!(
        make_default(&s, manager(NO_ROW), vat).await.0,
        StatusCode::NOT_FOUND
    );
    for default in [true, false] {
        let (status, _) = add(
            &s,
            manager(NO_ROW),
            json!({"name": "Orphan", "rate": 1, "type": "vat", "is_default": default}),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "is_default {default}");
    }
    assert!(rates(&pool, NO_ROW).await.is_empty());
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn adding_a_rate_refuses_what_the_column_cannot_hold() {
    let _guard = crate::infrastructure::TAX_FIXTURE.lock().await;
    let (pool, s) = setup(&[REFUSED]).await;
    add_rate(&s, REFUSED, "VAT", 11.0, true).await;

    for (case, body, expected) in [
        (
            "the Portal's old type",
            json!({"name": "Sales", "rate": 5, "type": "sales", "is_default": true}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "a rate above 100",
            json!({"name": "Typo", "rate": 110, "type": "vat", "is_default": true}),
            StatusCode::BAD_REQUEST,
        ),
        (
            "a name already used",
            json!({"name": "VAT", "rate": 12, "type": "vat", "is_default": true}),
            StatusCode::CONFLICT,
        ),
    ] {
        assert_eq!(add(&s, manager(REFUSED), body).await.0, expected, "{case}");
    }
    // None of them touched the default.
    assert_eq!(
        rates(&pool, REFUSED).await,
        vec![("VAT".into(), true, true)]
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn concurrent_default_changes_end_with_one_default_and_no_failure() {
    let _guard = crate::infrastructure::TAX_FIXTURE.lock().await;
    let (pool, s) = setup(&[RACE_NEW, RACE_SWITCH]).await;

    // A business with no rate yet: each add as the default must wait its turn.
    let mut adds = tokio::task::JoinSet::new();
    for i in 0..8 {
        let s = s.clone();
        adds.spawn(async move {
            add(
                &s,
                manager(RACE_NEW),
                json!({"name": format!("Rate {i}"), "rate": i, "type": "vat", "is_default": true}),
            )
            .await
            .0
        });
    }
    for status in adds.join_all().await {
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(rates(&pool, RACE_NEW).await.len(), 8);
    assert_eq!(defaults(&pool, RACE_NEW).await, 1);

    // Switching between different rates at once.
    let mut ids = Vec::new();
    for i in 0..8 {
        ids.push(add_rate(&s, RACE_SWITCH, &format!("Rate {i}"), i as f64, false).await);
    }
    let mut switches = tokio::task::JoinSet::new();
    for id in ids {
        let s = s.clone();
        switches.spawn(async move { make_default(&s, manager(RACE_SWITCH), id).await.0 });
    }
    for status in switches.join_all().await {
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(defaults(&pool, RACE_SWITCH).await, 1);
}
