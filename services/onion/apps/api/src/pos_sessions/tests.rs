use super::*;
use onion_hub_currency::infrastructure::SqlxCurrencyRepository;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, APP_POS};
use onion_pos_sessions::domain::{CloseSessionInput, CurrencyAmount, SessionError};
use sqlx::mysql::MySqlPoolOptions;

struct Tenant;

#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn session_currency_follows_location_then_active_business() {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    &mut *conn,
                    include_str!("../../../../contexts/pos-sessions/src/api/fixtures.sql"),
                )
                .await?;
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE fixture LIKE businesses;
                     ALTER TABLE fixture RENAME TO businesses;",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(
        "INSERT INTO businesses (id,owner_id,name,currency,is_active) VALUES
            (1,7,'First','LBP',TRUE),(2,7,'Second','EUR',TRUE),(3,7,'Inactive','CAD',FALSE);
         INSERT INTO pos_locations (id,business_id,owner_id,name) VALUES (4,1,7,'Default');
         INSERT INTO pos_locations (id,business_id,owner_id,name,currency) VALUES
            (5,2,7,'Blank','  '),(6,1,7,'Override','USD'),(7,3,7,'Inactive',NULL);
         INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,opening_cash) VALUES
            (10,1,7,7,4,500000),(11,2,7,7,5,20),(12,1,7,8,6,10),(13,3,7,7,7,30);
         INSERT INTO pos_cash_movements
            (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place) VALUES
            (1,4,10,7,'drop',100000,'LBP','drawer',10,'safe');"
    ).execute(&pool).await.unwrap();
    let sessions = service(
        pool.clone(),
        Arc::new(Tenant),
        Arc::new(SqlxCurrencyRepository::new(pool.clone())),
    );
    let admin = |business_id, user_id| AuthUser {
        business_id,
        user_id,
        effective_access: Some(EffectiveAccess {
            is_admin: true,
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
    assert_eq!(
        sessions.cash(1, &admin(1, 8), 12).await.unwrap().currency,
        "USD"
    );
    let cash = sessions.cash(1, &admin(1, 7), 10).await.unwrap();
    assert_eq!(cash.currency, "LBP");
    assert_eq!(cash.expected_cents(), 40_000_000);
    assert_eq!(
        sessions.cash(2, &admin(2, 7), 11).await.unwrap().currency,
        "EUR"
    );
    for (business, staff, id) in [(2, 7, 10), (1, 8, 10), (3, 7, 13)] {
        assert!(matches!(
            sessions.cash(business, &admin(business, staff), id).await,
            Err(SessionError::SessionNotFound)
        ));
    }

    for counted in [400000.0, 399999.0] {
        let input = CloseSessionInput {
            id: 10,
            owner_id: 7,
            business_id: 1,
            staff_id: 7,
            closing_float: counted,
            ..Default::default()
        };
        let counts = sessions.close(&admin(1, 7), input).await.unwrap().counts;
        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].currency, "LBP");
        assert_eq!(counts[0].expected, CurrencyAmount(400_000_000));
        assert_eq!(counts[0].counted, Some(counts[0].expected));
    }
    let events: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_audit_log WHERE business_id=1 AND session_id=10",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(events, 1);
}
