use super::*;
use crate::domain::hash_pin;
use crate::infrastructure::{
    SqlxManagerRepository, SqlxOwnerCredentialVerifier, SqlxPinAttemptStore,
};
use axum::body::Body;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess};
use onion_platform::posoperator::{PosOperatorToken, SignIn};

struct SameBusiness;
#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for SameBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

/// Maya signed in at location 4, register 40.
struct Till;
#[async_trait::async_trait]
impl SignIns for Till {
    async fn current(&self, token: &str, business: i64, _: i64) -> sqlx::Result<Option<SignIn>> {
        if token == "history-down" {
            return Err(sqlx::Error::PoolClosed);
        }
        Ok((business == 1 && token == "maya").then_some(SignIn {
            location: 4,
            terminal: Some(40),
            user: 20,
            roster: 31,
            session_id: None,
            issued_at: 0,
            expires_at: 0,
        }))
    }
}

fn device(business_id: i64) -> AuthUser {
    let app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        permissions: vec!["pos:orders:view".into()],
        permission_scopes: [("pos:orders:view".to_string(), vec![])].into(),
        ..Default::default()
    };
    AuthUser {
        user_id: 7,
        business_id,
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn an_override_names_the_manager_who_allowed_it_and_never_a_stranger() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "businesses",
        "authorization_business_members",
        "pos_manager_pins",
        "pos_manager_pin_attempts",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE fixture LIKE {table}; ALTER TABLE fixture RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    // Manager 22 works here. Someone gave a PIN to 99, who belongs to nobody here.
    let [manager, stranger] = ["728364", "615243"].map(|pin| hash_pin(pin).unwrap());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO businesses(id,owner_id,name) VALUES (1,1,'Two Shots'),(2,30,'Other');
         INSERT INTO authorization_business_members(business_id,user_id,status) VALUES (1,22,'active'),(2,99,'active');
         INSERT INTO pos_manager_pins(owner_id,business_id,staff_id,pin_hash) VALUES (1,1,22,'{manager}'),(1,1,99,'{stranger}');"
    )))
    .execute(&pool)
    .await?;
    let service = Arc::new(ManagerService::new(
        Arc::new(SqlxManagerRepository::new(pool.clone())),
        Arc::new(SqlxPinAttemptStore::new(pool.clone())),
        Arc::new(SqlxOwnerCredentialVerifier::new(pool.clone())),
        Arc::new(SameBusiness),
    ));
    let verify = |business, token: &str, pin: &str| {
        let mut request = Request::new(Body::from(format!(r#"{{"pin":"{pin}"}}"#)));
        request
            .extensions_mut()
            .insert(PosOperatorToken(token.into()));
        let service = service.clone();
        async move {
            verify_pin(
                State(service),
                Extension(Arc::new(Till)),
                Extension(device(business)),
                request,
            )
            .await
            .status()
            .as_u16()
        }
    };
    assert_eq!(verify(1, "maya", "728364").await, 200);
    assert_eq!(verify(1, "history-down", "615243").await, 500);
    assert_eq!(verify(1, "", "615243").await, 200);
    assert_eq!(verify(1, "maya", "915273").await, 401);
    assert_eq!(verify(1, "maya", "915273").await, 401);
    // Locked by now, so the PIN is not looked at. The other business is not.
    sqlx::query("UPDATE pos_manager_pin_attempts SET failures=5 WHERE business_id=1")
        .execute(&pool)
        .await?;
    for _ in 0..3 {
        assert_eq!(verify(1, "maya", "728364").await, 401);
    }
    assert_eq!(verify(2, "maya", "728364").await, 401);

    type Row = (
        String,
        i64,
        i64,
        Option<i64>,
        i64,
        Option<i64>,
        Option<i64>,
        String,
    );
    let lines: Vec<Row> = sqlx::query_as(
        "SELECT action,business_id,branch_id,terminal_id,employee_id,pos_user_id,entity_id,
            CAST(after_state AS CHAR) FROM pos_audit_log WHERE recorded_by_user_id=7 ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    let allowed = |location, terminal, employee, manager, asked: &str| {
        (
            "people.override_allowed".to_string(),
            1,
            location,
            terminal,
            employee,
            None,
            Some(manager),
            format!(r#"{{"asked_by": {asked}}}"#),
        )
    };
    assert_eq!(lines[0], allowed(4, Some(40), 22, 22, "20"));
    assert_eq!(lines[1], allowed(0, None, 7, 99, "7"));
    let refused = || {
        (
            "people.override_refused".to_string(),
            1,
            4,
            Some(40),
            20,
            Some(31),
            None,
            "{}".to_string(),
        )
    };
    // Two wrong PINs, then one line for the wait however often it was tried.
    assert_eq!(lines[2..], [refused(), refused(), refused()]);

    sqlx::query("DELETE FROM pos_manager_pin_attempts")
        .execute(&pool)
        .await?;
    sqlx::query("ALTER TABLE pos_audit_log DROP COLUMN action")
        .execute(&pool)
        .await?;
    assert_eq!(verify(1, "maya", "728364").await, 200);
    Ok(())
}
