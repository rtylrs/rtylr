use onion_pager::{application::Pager, domain::PagerError, infrastructure::SqlxVenues};
use onion_platform::{
    auth::AuthUser,
    authorization::{EffectiveAccess, EffectiveAppAccess, APP_POS},
    backplane::Backplane,
    tenant::TenantResolver,
};
use onion_pos_orders::{application::Orders, infrastructure::SqlOrders};
use sqlx::MySqlPool;
use std::sync::Arc;
use voxie_contracts::contracts::pager::v1::types::UpdateSettingsRequest;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

async fn stored(pool: &MySqlPool, ticket: i64) -> (String, Option<String>, Option<String>) {
    sqlx::query_as(
        "SELECT status,CAST(order_status AS CHAR),cancel_reason FROM pager_tickets WHERE id=?",
    )
    .bind(ticket)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_refused_cancel_leaves_no_reason_on_the_ticket() {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let business: i64 = sqlx::query_scalar("SELECT CAST(UUID_SHORT() % 1000000000000 AS SIGNED)")
        .fetch_one(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO businesses(id,name,slug,owner_id,is_active) VALUES(?,CONCAT('Pager ',?),UUID(),?,1)")
        .bind(business)
        .bind(business)
        .bind(business)
        .execute(&pool)
        .await
        .unwrap();
    let order = sqlx::query(
        "INSERT INTO pos_orders(owner_id,business_id,order_number,status,total,payment_status)
         VALUES(?,?,UUID(),'ready',20,'paid')",
    )
    .bind(business)
    .bind(business)
    .execute(&pool)
    .await
    .unwrap()
    .last_insert_id() as i64;
    let pager = Pager::new(
        Orders {
            repository: Arc::new(SqlOrders(pool.clone())),
            backplane: Arc::new(Backplane::from_env().unwrap()),
        },
        Arc::new(SqlxVenues(pool.clone())),
        Arc::new(Tenant),
        String::new(),
    );
    let owner = AuthUser {
        user_id: business,
        business_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: true,
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let settings = UpdateSettingsRequest {
        enabled: Some(true),
        counter_orders: Some(true),
        ..Default::default()
    };
    assert!(pager.update(&owner, settings).await.is_ok());
    let Ok(ticket) = pager.counter(&owner, order).await else {
        panic!("the counter must open a ticket for the order");
    };
    let before = stored(&pool, ticket.id).await;
    assert_eq!(before.2, None);

    assert!(matches!(
        pager
            .order_status(&owner, ticket.id, "cancelled", "Sold out")
            .await,
        Err(PagerError::OrderRefused)
    ));
    assert_eq!(stored(&pool, ticket.id).await, before);
    let status = "SELECT status FROM pos_orders WHERE id=?";
    let kept: String = sqlx::query_scalar(status)
        .bind(order)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, "ready");

    sqlx::query("UPDATE pos_orders SET payment_status='unpaid' WHERE id=?")
        .bind(order)
        .execute(&pool)
        .await
        .unwrap();
    let Ok(cancelled) = pager
        .order_status(&owner, ticket.id, "cancelled", " Sold out ")
        .await
    else {
        panic!("an unpaid order can be cancelled");
    };
    assert_eq!(cancelled.cancel_reason, "Sold out");
    assert_eq!(
        stored(&pool, ticket.id).await,
        (
            "cancelled".into(),
            Some("cancelled".into()),
            Some("Sold out".into())
        )
    );
}
