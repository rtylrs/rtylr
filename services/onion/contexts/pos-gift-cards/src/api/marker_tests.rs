use super::*;
use crate::infrastructure::SqlxGiftCardRepository;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};

struct Tenant;
#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

async fn redeem(service: &Arc<GiftCardsService>, role: &str, id: i64) -> StatusCode {
    let user = AuthUser {
        business_id: 71,
        user_id: 9,
        effective_access: Some(EffectiveAccess {
            business_id: 71,
            is_owner: role == "owner",
            is_admin: role == "admin",
            apps: vec![EffectiveAppAccess {
                app_id: APP_POS.into(),
                licensed: true,
                has_access: true,
                permissions: if role == "cashier" {
                    vec!["pos:gift_cards:manage".into()]
                } else {
                    vec![]
                },
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let body = serde_json::json!({"order_id":id.to_string(),"amount":1}).to_string();
    redeem_gift_card(
        State(service.clone()),
        Extension(user),
        Path("LOCAL".into()),
        Request::new(axum::body::Body::from(body)),
    )
    .await
    .status()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn register_gift_settlement_blocks_another_debit() -> sqlx::Result<()> {
    let pool = crate::infrastructure::gift_test_pool().await?;
    sqlx::raw_sql(
        "INSERT INTO pos_gift_cards(id,owner_id,business_id,code,initial_amount,current_balance,is_active) VALUES
         (1,71,71,'LOCAL',20,20,TRUE);
         INSERT INTO pos_orders(id,owner_id,business_id,order_number,status,payment_status,total) VALUES
         (5,71,71,'A','paid','paid',50),(6,71,71,'B','paid','paid',50),(7,71,71,'C','pending','unpaid',50);
         INSERT INTO pos_audit_log(business_id,branch_id,employee_id,action,entity_type,entity_id) VALUES
         (71,1,1,'gift_card.settled','order',5),(72,1,1,'gift_card.settled','order',6);",
    )
    .execute(&pool)
    .await?;
    let service = Arc::new(GiftCardsService::new(
        Arc::new(SqlxGiftCardRepository::new(pool.clone())),
        Arc::new(Tenant),
    ));
    assert_eq!(redeem(&service, "member", 5).await, StatusCode::FORBIDDEN);
    for role in ["owner", "admin", "cashier"] {
        assert_eq!(
            redeem(&service, role, 5).await,
            StatusCode::BAD_REQUEST,
            "{role}"
        );
    }
    assert_eq!(redeem(&service, "cashier", 6).await, StatusCode::OK);
    assert_eq!(redeem(&service, "owner", 7).await, StatusCode::OK);
    let state: (String, i64) = sqlx::query_as(
        "SELECT CAST(current_balance AS CHAR),
            (SELECT COUNT(*) FROM pos_gift_card_transactions WHERE business_id=71 AND gift_card_id=1)
         FROM pos_gift_cards WHERE business_id=71 AND id=1",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(state, ("18.00".into(), 2));
    Ok(())
}
