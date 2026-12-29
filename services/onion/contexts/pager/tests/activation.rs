use onion_pager::{application::Pager, domain::PagerError, infrastructure::SqlxVenues};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, APP_POS},
    backplane::Backplane,
    tenant::TenantResolver,
};
use onion_pos_orders::{application::Orders, infrastructure::SqlOrders};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::sync::Arc;
use voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest;

struct TestTenant;

#[async_trait::async_trait]
impl TenantResolver for TestTenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

async fn staff(pool: &MySqlPool, role: &str) -> AuthUser {
    let permissions = sqlx::query_scalar(
        "SELECT p.permission_key FROM authorization_roles r
         JOIN authorization_role_permissions p ON p.role_id=r.id
         WHERE r.business_id=0 AND r.is_system=TRUE AND r.app_id='pos' AND r.role_key=?",
    )
    .bind(role)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!permissions.is_empty(), "missing role grants for {role}");
    AuthUser {
        user_id: 9,
        business_id: 71,
        effective_access: Some(EffectiveAccess {
            business_id: 71,
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn cafe() -> (MySqlPool, Pager) {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE cafes LIKE businesses;
         INSERT INTO cafes(id,owner_id,name,slug,is_active)
         VALUES (71,7,'Cafe','cafe',1),(72,8,'Other','other',1);
         ALTER TABLE cafes RENAME TO businesses;
         CREATE TEMPORARY TABLE settings_fixture LIKE pager_settings;
         ALTER TABLE settings_fixture RENAME TO pager_settings;
         CREATE TEMPORARY TABLE tickets_fixture LIKE pager_tickets;
         ALTER TABLE tickets_fixture RENAME TO pager_tickets;
         CREATE TEMPORARY TABLE subscriptions_fixture LIKE pager_push_subscriptions;
         ALTER TABLE subscriptions_fixture RENAME TO pager_push_subscriptions;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let pager = Pager::new(
        Orders {
            repository: Arc::new(SqlOrders(pool.clone())),
            backplane: Arc::new(Backplane::from_env().unwrap()),
        },
        Arc::new(SqlxVenues(pool.clone())),
        Arc::new(TestTenant),
        String::new(),
    );
    (pool, pager)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn pos_admin_can_enable_customer_scans_for_their_cafe() {
    let (pool, pager) = cafe().await;
    let enable = || UpdateSettingsRequest {
        enabled: Some(true),
        ..Default::default()
    };
    for role in ["pos.cashier", "pos.location_manager"] {
        assert!(matches!(
            pager.update(&staff(&pool, role).await, enable()).await,
            Err(PagerError::Forbidden)
        ));
    }
    assert!(matches!(
        pager.scan("cafe").await,
        Err(PagerError::VenueNotFound)
    ));
    let manager = staff(&pool, "pos.admin").await;
    assert!(pager.update(&manager, enable()).await.is_ok());
    assert!(pager.settings(&manager).await.is_ok_and(|s| s.enabled));
    let Ok(scan) = pager.scan("cafe").await else {
        panic!("the enabled cafe must accept scans");
    };
    let business: i64 =
        sqlx::query_scalar("SELECT business_id FROM pager_tickets WHERE public_token=?")
            .bind(scan.token)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(business, 71);
    assert!(matches!(
        pager.scan("other").await,
        Err(PagerError::VenueNotFound)
    ));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn marking_a_scan_ready_records_its_wait_in_insights() {
    use onion_pager::domain::ticket::Action;

    let (pool, pager) = cafe().await;
    let manager = staff(&pool, "pos.admin").await;
    let enable = UpdateSettingsRequest {
        enabled: Some(true),
        ..Default::default()
    };
    assert!(pager.update(&manager, enable).await.is_ok());
    let Ok(scan) = pager.scan("cafe").await else {
        panic!("expected a customer scan");
    };
    sqlx::query("UPDATE pager_tickets SET created_at=created_at - INTERVAL 90 SECOND WHERE public_token=?")
        .bind(&scan.token)
        .execute(&pool)
        .await
        .unwrap();
    let id: i64 = sqlx::query_scalar("SELECT id FROM pager_tickets WHERE public_token=?")
        .bind(scan.token)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(pager.label(&manager, id, "42", None).await.is_ok());
    assert!(pager.stats(&manager, 7).await.is_ok_and(|s| s.ready == 0));
    assert!(pager.transition(&manager, id, Action::Ready).await.is_ok());
    let Ok(stats) = pager.stats(&manager, 7).await else {
        panic!("expected wait statistics");
    };
    assert_eq!(stats.ready, 1);
    assert!(stats.average >= 89);
    assert_eq!(stats.median, stats.average);
    assert_eq!(stats.longest, stats.average);
}
