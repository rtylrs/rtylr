use super::*;
use crate::infrastructure::SqlxCrmSettingsRepository;
use axum::body::{to_bytes, Body};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::tenant::TenantResolver;
use serde_json::{json, Value};
use sqlx::mysql::{MySqlPool, MySqlPoolOptions};

const BEIRUT: i64 = 1;
const OTHER: i64 = 2;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        match (business_id, user_id) {
            (BEIRUT, 11..=14) | (OTHER, 21) => Ok(business_id),
            _ => Err("no business scope".into()),
        }
    }
}

enum Role {
    Owner,
    Admin,
    CrmMember,
    MemberWithoutCrm,
}

fn caller(business_id: i64, user_id: i64, role: Role) -> AuthUser {
    let apps = match role {
        Role::CrmMember => vec![EffectiveAppAccess {
            app_id: "crm".into(),
            licensed: true,
            has_access: true,
            ..Default::default()
        }],
        _ => Vec::new(),
    };
    AuthUser {
        user_id,
        business_id,
        effective_access: Some(EffectiveAccess {
            business_id,
            is_owner: matches!(role, Role::Owner),
            is_admin: matches!(role, Role::Admin),
            apps,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn owner(business_id: i64) -> AuthUser {
    let user_id = if business_id == BEIRUT { 11 } else { 21 };
    caller(business_id, user_id, Role::Owner)
}

/// Shadows the migrated tables with empty per-connection copies, so the test
/// sees the real column defaults without touching shared rows.
async fn pool() -> MySqlPool {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE business_fixture LIKE businesses;
                     ALTER TABLE business_fixture RENAME TO businesses;
                     CREATE TEMPORARY TABLE crm_settings_fixture LIKE crm_settings;
                     ALTER TABLE crm_settings_fixture RENAME TO crm_settings;",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO businesses (id, name, owner_id, country, timezone) \
         VALUES (?, 'Beirut cafe', 11, 'LB', 'Asia/Beirut')",
    )
    .bind(BEIRUT)
    .execute(&pool)
    .await
    .unwrap();
    // The second business keeps the column default, as most sign-ups do.
    sqlx::query("INSERT INTO businesses (id, name, owner_id) VALUES (?, 'Other shop', 21)")
        .bind(OTHER)
        .execute(&pool)
        .await
        .unwrap();
    pool
}

fn service(pool: &MySqlPool) -> Arc<CrmSettingsService> {
    Arc::new(CrmSettingsService::new(
        Arc::new(SqlxCrmSettingsRepository::new(pool.clone())),
        Arc::new(Tenant),
    ))
}

async fn timezone(service: &Arc<CrmSettingsService>, user: &AuthUser) -> String {
    let response = get_settings(State(service.clone()), Extension(user.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 64 * 1024).await.unwrap()).unwrap();
    body["settings"]["timezone"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

async fn save(service: &Arc<CrmSettingsService>, user: &AuthUser, zone: &str) -> StatusCode {
    let body = json!({
        "default_consent": true,
        "from_email": "",
        "from_name": "Team",
        "sms_sender_id": "",
        "timezone": zone,
    });
    let request = Request::new(Body::from(body.to_string()));
    update_settings(State(service.clone()), Extension(user.clone()), request)
        .await
        .status()
}

async fn stored(pool: &MySqlPool, business_id: i64) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT timezone FROM crm_settings WHERE business_id = ?",
    )
    .bind(business_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL"]
async fn unsaved_crm_zone_follows_each_business() {
    let pool = pool().await;
    let service = service(&pool);

    assert_eq!(timezone(&service, &owner(BEIRUT)).await, "Asia/Beirut");
    // A business left on the UTC column default has no zone of its own, so the
    // Portal falls back to the reader's browser zone.
    assert_eq!(timezone(&service, &owner(OTHER)).await, "");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL"]
async fn saved_crm_zone_is_kept_for_its_business_only() {
    let pool = pool().await;
    let service = service(&pool);

    assert_eq!(
        save(&service, &owner(BEIRUT), "Europe/Paris").await,
        StatusCode::OK
    );

    assert_eq!(timezone(&service, &owner(BEIRUT)).await, "Europe/Paris");
    assert_eq!(timezone(&service, &owner(OTHER)).await, "");
    assert_eq!(stored(&pool, BEIRUT).await.as_deref(), Some("Europe/Paris"));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL"]
async fn stored_utc_default_and_cleared_zone_follow_the_business() {
    let pool = pool().await;
    let service = service(&pool);
    // Rows saved before this fix hold UTC, which the CRM picker never offered.
    sqlx::query("INSERT INTO crm_settings (owner_id, business_id, timezone) VALUES (11, ?, 'UTC')")
        .bind(BEIRUT)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(timezone(&service, &owner(BEIRUT)).await, "Asia/Beirut");

    assert_eq!(save(&service, &owner(BEIRUT), "").await, StatusCode::OK);
    assert_eq!(stored(&pool, BEIRUT).await, None);
    assert_eq!(timezone(&service, &owner(BEIRUT)).await, "Asia/Beirut");
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL"]
async fn only_owners_and_admins_change_the_crm_zone() {
    let pool = pool().await;
    let service = service(&pool);

    let crm_member = caller(BEIRUT, 13, Role::CrmMember);
    let member = caller(BEIRUT, 14, Role::MemberWithoutCrm);
    assert_eq!(
        save(&service, &crm_member, "Asia/Tokyo").await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        save(&service, &member, "Asia/Tokyo").await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(timezone(&service, &crm_member).await, "Asia/Beirut");

    assert_eq!(
        save(&service, &owner(BEIRUT), "Asia/Dubai").await,
        StatusCode::OK
    );
    let admin = caller(BEIRUT, 12, Role::Admin);
    assert_eq!(
        save(&service, &admin, "Europe/Istanbul").await,
        StatusCode::OK
    );
    assert_eq!(timezone(&service, &crm_member).await, "Europe/Istanbul");
    assert_eq!(timezone(&service, &owner(OTHER)).await, "");
}
