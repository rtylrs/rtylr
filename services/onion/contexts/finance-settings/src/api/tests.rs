use super::*;
use crate::infrastructure::{fixture, SqlxSettingsRepository};
use axum::body::{to_bytes, Body};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::MySqlPoolOptions;

const OWNER: i64 = 11;
const MANAGER: i64 = 12;
const NO_FINANCE: i64 = 13;
const VIEWER: i64 = 14;
const ADMIN: i64 = 21;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        match (business_id, user_id) {
            (1, 11..=14) | (2, 21) => Ok(business_id),
            _ => Err("no business scope".into()),
        }
    }
}

/// `finance` is the caller's Finance permissions, or None without Finance access.
fn caller(business_id: i64, user_id: i64, finance: Option<&[&str]>) -> AuthUser {
    let mut apps = vec![EffectiveAppAccess {
        app_id: "pos".into(),
        has_access: true,
        licensed: true,
        permissions: vec![MANAGE_PERMISSION.into()],
        ..Default::default()
    }];
    if let Some(permissions) = finance {
        apps.push(EffectiveAppAccess {
            app_id: APP_FINANCE.into(),
            has_access: true,
            licensed: true,
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        });
    }
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: user_id == OWNER,
            is_admin: user_id == ADMIN,
            apps,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn owner() -> AuthUser {
    caller(1, OWNER, Some(&[]))
}
fn admin() -> AuthUser {
    caller(2, ADMIN, Some(&[]))
}
fn manager() -> AuthUser {
    caller(
        1,
        MANAGER,
        Some(&["finance:reports:view", MANAGE_PERMISSION]),
    )
}
fn viewer() -> AuthUser {
    caller(
        1,
        VIEWER,
        Some(&["finance:reports:view", "finance:tax:configure"]),
    )
}
fn no_finance() -> AuthUser {
    caller(1, NO_FINANCE, None)
}

fn service(pool: sqlx::MySqlPool) -> Arc<FinanceSettingsService> {
    Arc::new(FinanceSettingsService::new(
        Arc::new(SqlxSettingsRepository::new(pool)),
        Arc::new(Tenant),
    ))
}

async fn closed_service() -> Arc<FinanceSettingsService> {
    let pool = MySqlPoolOptions::new()
        .connect_lazy("mysql://localhost/unused")
        .unwrap();
    pool.close().await;
    service(pool)
}

async fn get(service: &Arc<FinanceSettingsService>, user: &AuthUser) -> Response {
    get_settings(State(service.clone()), Extension(user.clone())).await
}

async fn put(service: &Arc<FinanceSettingsService>, user: &AuthUser, body: Value) -> Response {
    let request = Request::new(Body::from(body.to_string()));
    update_settings(State(service.clone()), Extension(user.clone()), request).await
}

async fn settings(response: Response) -> dto::FinanceSettings {
    assert_eq!(response.status(), StatusCode::OK);
    serde_json::from_slice(&to_bytes(response.into_body(), 8192).await.unwrap()).unwrap()
}

fn body(company: &str, email: &str, color: &str, prefix: &str, notes: &str) -> Value {
    json!({
        "company_name": company,
        "billing_email": email,
        "brand_color": color,
        "invoice_prefix": prefix,
        "invoice_notes": notes,
    })
}

fn valid() -> Value {
    body(
        "Two Shots",
        "billing@example.com",
        "#123abc",
        "TS",
        "Thanks",
    )
}

#[tokio::test]
async fn only_finance_members_read_and_only_managers_save() {
    let api = closed_service().await;
    let other_business = caller(2, MANAGER, Some(&[MANAGE_PERMISSION]));
    let owner_without_finance = AuthUser {
        effective_access: Some(EffectiveAccess {
            business_id: 1,
            is_owner: true,
            ..Default::default()
        }),
        ..caller(1, OWNER, None)
    };
    for denied in [no_finance(), other_business.clone(), owner_without_finance] {
        assert_eq!(get(&api, &denied).await.status(), StatusCode::FORBIDDEN);
        assert_eq!(
            put(&api, &denied, valid()).await.status(),
            StatusCode::FORBIDDEN
        );
    }
    // A Finance member without the manage permission reads but never saves,
    // even when they hold other high-risk Finance permissions.
    assert_eq!(
        put(&api, &viewer(), valid()).await.status(),
        StatusCode::FORBIDDEN
    );
    // Past the checks, the closed pool answers 500: the request reached storage.
    for allowed in [owner(), admin(), manager(), viewer()] {
        assert_eq!(
            get(&api, &allowed).await.status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
    for allowed in [owner(), admin(), manager()] {
        assert_eq!(
            put(&api, &allowed, valid()).await.status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}

#[tokio::test]
async fn rejects_bad_input_before_storage() {
    let api = closed_service().await;
    let long = "x".repeat(256);
    let long_notes = "x".repeat(2001);
    for bad in [
        body("A", "", "10b981", "INV", ""),
        body("A", "", "#10b98", "INV", ""),
        body("A", "", "red", "INV", ""),
        body("A", "", "#10b981", "", ""),
        body("A", "", "#10b981", "INV 1", ""),
        body("A", "", "#10b981", "-INV", ""),
        body("A", "", "#10b981", "ABCDEFGHIJKLMNOPQ", ""),
        body(&long, "", "#10b981", "INV", ""),
        body("A", "not-an-email", "#10b981", "INV", ""),
        body("A", "", "#10b981", "INV", &long_notes),
        json!({}),
        json!({"brand_color": 5, "invoice_prefix": "INV"}),
    ] {
        let response = put(&api, &manager(), bad.clone()).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn keeps_each_business_settings_apart_and_reads_defaults_before_the_first_save() {
    let pool = fixture::pool().await;
    fixture::business(&pool, 1, "Two Shots Coffee", Some(" lbp ")).await;
    fixture::business(&pool, 2, "Second Shop", None).await;
    fixture::tax(&pool, 1, "5.00", false, true).await;
    fixture::tax(&pool, 1, "11.00", true, true).await;
    fixture::tax(&pool, 2, "7.50", true, false).await;
    let api = service(pool.clone());

    let first = settings(get(&api, &viewer()).await).await;
    assert_eq!(first.company_name, "Two Shots Coffee");
    assert_eq!(first.currency, "LBP");
    assert_eq!(first.default_tax_rate, 11.0);
    assert_eq!(first.invoice_prefix, "INV");
    assert_eq!(first.brand_color, "#10b981");
    assert!(!first.saved);
    assert_eq!(first.updated_at, None);

    let second = settings(get(&api, &admin()).await).await;
    assert_eq!(second.company_name, "Second Shop");
    assert_eq!(second.currency, "USD");
    assert_eq!(second.default_tax_rate, 0.0);

    let mut sneaky = body(
        "  Two Shots SAL  ",
        "billing@twoshots.example",
        "#ABCDEF",
        "TS-2026",
        "Merci\n",
    );
    sneaky["business_id"] = json!(2);
    sneaky["updated_by"] = json!(99);
    sneaky["currency"] = json!("EUR");
    let saved = settings(put(&api, &owner(), sneaky).await).await;
    assert!(saved.saved);
    assert!(saved.updated_at.is_some());
    assert_eq!(saved.company_name, "Two Shots SAL");
    assert_eq!(saved.brand_color, "#abcdef");
    assert_eq!(saved.invoice_notes, "Merci");
    assert_eq!(saved.currency, "LBP");
    assert_eq!(fixture::saved_by(&pool, 1).await, Some(OWNER));
    assert_eq!(fixture::saved_by(&pool, 2).await, None);

    // Every member with Finance access reads what the owner saved.
    let read = settings(get(&api, &viewer()).await).await;
    assert_eq!(read.company_name, "Two Shots SAL");
    assert_eq!(read.billing_email, "billing@twoshots.example");
    assert_eq!(read.invoice_prefix, "TS-2026");
    assert_eq!(read.default_tax_rate, 11.0);
    assert_eq!(
        get(&api, &no_finance()).await.status(),
        StatusCode::FORBIDDEN
    );

    let other =
        settings(put(&api, &admin(), body("Second Shop", "", "#000000", "SS", "")).await).await;
    assert_eq!(other.invoice_prefix, "SS");
    assert_eq!(fixture::saved_by(&pool, 2).await, Some(ADMIN));
    assert_eq!(
        settings(get(&api, &owner()).await).await.invoice_prefix,
        "TS-2026"
    );

    let updated = settings(
        put(
            &api,
            &manager(),
            body("Two Shots SAL", "", "#10b981", "INV", ""),
        )
        .await,
    )
    .await;
    assert_eq!(updated.billing_email, "");
    assert_eq!(updated.invoice_prefix, "INV");
    assert_eq!(fixture::saved_by(&pool, 1).await, Some(MANAGER));
    assert_eq!(
        put(&api, &viewer(), valid()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        settings(get(&api, &admin()).await).await.invoice_prefix,
        "SS"
    );
}

/// zz_finance_tax_single_default.sql: a business whose only rate is active
/// and not its default gets it as the default new invoice lines start with.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn the_only_active_rate_of_a_business_becomes_its_default_tax() {
    const MIGRATION: &str = include_str!(
        "../../../../internal/modules/finance/sql/schema/finance/zz_finance_tax_single_default.sql"
    );
    let pool = fixture::pool().await;
    for (id, name) in [
        (1, "Only rate"),
        (2, "Two rates"),
        (3, "Switched off"),
        (4, "Already chosen"),
        (5, "No rate"),
        (6, "One of two switched off"),
        (7, "Legacy row"),
    ] {
        fixture::business(&pool, id, name, None).await;
    }
    fixture::tax(&pool, 1, "11.00", false, true).await;
    fixture::tax(&pool, 2, "11.00", false, true).await;
    fixture::tax(&pool, 2, "5.00", false, true).await;
    fixture::tax(&pool, 3, "7.00", false, false).await;
    fixture::tax(&pool, 4, "8.50", true, true).await;
    fixture::tax(&pool, 6, "9.00", false, true).await;
    fixture::tax(&pool, 6, "3.00", false, false).await;
    // A legacy row with neither flag set reads as active and not the default.
    sqlx::query(
        "INSERT INTO finance_tax_config \
           (owner_id, business_id, name, rate, type, is_default, is_active) \
         VALUES (7, 7, 'Legacy', 4.00, 'vat', NULL, NULL)",
    )
    .execute(&pool)
    .await
    .unwrap();
    // Legacy rows of no business are never read.
    fixture::tax(&pool, 0, "12.00", false, true).await;

    // Run twice: rerunning changes nothing more.
    for _ in 0..2 {
        sqlx::raw_sql(MIGRATION).execute(&pool).await.unwrap();
    }

    let defaults: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT business_id, COUNT(*) FROM finance_tax_config \
         WHERE is_default = TRUE GROUP BY business_id ORDER BY business_id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(defaults, vec![(1, 1), (4, 1), (7, 1)]);

    // The rate Finance settings give new invoice lines.
    use crate::application::SettingsRepository;
    let repository = SqlxSettingsRepository::new(pool.clone());
    for (business, expected) in [
        (1, Some(11.0)),
        (2, None),
        (3, None),
        (4, Some(8.5)),
        (5, None),
        (6, None),
        (7, Some(4.0)),
    ] {
        let snapshot = repository.snapshot(business).await.unwrap();
        assert_eq!(snapshot.default_tax_rate, expected, "business {business}");
    }
}
