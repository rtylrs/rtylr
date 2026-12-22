use super::*;
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS};
use sqlx::mysql::MySqlPoolOptions;

struct Access;
#[async_trait::async_trait]
impl SafeLocations for Access {
    async fn location_belongs_to_business(
        &self,
        business: i64,
        location: i64,
    ) -> Result<bool, String> {
        if location == 500 {
            return Err("location lookup unavailable".into());
        }
        Ok(matches!((business, location), (1, 2 | 3) | (2, 4)))
    }
}
#[async_trait::async_trait]
impl TenantResolver for Access {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        if business_id == 0 {
            return Err("business unavailable".into());
        }
        Ok(business_id)
    }
}
#[async_trait::async_trait]
impl onion_pos_orders::application::resume::EmployeeAccess for Access {
    async fn load_employee(&self, _: i64, _: i64) -> Option<AuthUser> {
        panic!("unexpected employee lookup")
    }
}

pub(super) fn actor(
    business_id: i64,
    owner: bool,
    admin: bool,
    location: Option<&str>,
) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    let scope = |id: &str| Scope {
        scope_type: "pos_location".into(),
        id: id.into(),
    };
    app.permissions.push("pos:orders:view".into());
    app.permission_scopes
        .insert("pos:orders:view".into(), vec![scope("3")]);
    if let Some(id) = location {
        app.permissions.push("pos:cash:view".into());
        app.permission_scopes.insert(
            "pos:cash:view".into(),
            if id.is_empty() {
                vec![]
            } else {
                vec![scope(id)]
            },
        );
    }
    AuthUser {
        business_id,
        user_id: 7,
        effective_access: Some(EffectiveAccess {
            is_owner: owner,
            is_admin: admin,
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn register(pool: sqlx::MySqlPool) -> Arc<Register> {
    Arc::new(Register {
        tenant: Arc::new(Access),
        safe_locations: Arc::new(Access),
        files: onion_cdn::file_links::FileLinks {
            base: String::new(),
            secret: String::new(),
        },
        orders: Orders {
            repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        gate: Arc::new(Gate::new("", Arc::new(Access))),
        ledger: Ledger(pool),
    })
}

#[tokio::test]
async fn safe_access_rejects_unrelated_grants_and_unavailable_locations() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    pool.close().await;
    let register = register(pool);
    let read = |user, id: i64| {
        safe(
            State(register.clone()),
            Extension(user),
            RawQuery(Some(format!("location_id={id}"))),
        )
    };
    let member = actor(1, false, false, Some("2"));
    let owner = actor(1, true, false, None);
    assert!(!onion_platform::access_policy::is_anonymous_route(
        "/pos/cash/v1/safe-balances"
    ));
    for user in [
        AuthUser::default(),
        actor(0, true, false, None),
        actor(1, false, false, None),
        member.clone(),
    ] {
        assert_eq!(
            read(user, 3).await.unwrap_err().status(),
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        read(owner.clone(), 500).await.unwrap_err().status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    for id in [4, 999] {
        assert_eq!(
            read(owner.clone(), id).await.unwrap_err().status(),
            StatusCode::NOT_FOUND
        );
    }
}

async fn safe_pool() -> sqlx::Result<sqlx::MySqlPool> {
    MySqlPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::Executor::execute(
                    conn,
                    "CREATE TEMPORARY TABLE fixture LIKE pos_cash_movements;
                     ALTER TABLE fixture RENAME TO pos_cash_movements;",
                )
                .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
}

#[tokio::test]
async fn safe_balance_read_preserves_pool_failure() {
    let pool = MySqlPoolOptions::new().connect_lazy_with(Default::default());
    pool.close().await;
    let error = infrastructure::balances(&pool, 1, 2).await.unwrap_err();
    assert!(matches!(error, sqlx::Error::PoolClosed));
    assert!(movement_error_detail(&error).contains("closed pool"));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn safe_balance_decode_failure_is_private_and_scoped() -> sqlx::Result<()> {
    let pool = safe_pool().await?;
    sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id)
        VALUES (1,3,6,7,'drop',4,'AED','drawer',6,'safe',3),
               (1,3,6,7,'drop',6000000000000,'USD','drawer',6,'safe',3),
               (1,3,6,7,'drop',6000000000000,'USD','drawer',6,'safe',3),
               (2,3,7,8,'drop',8,'USD','drawer',7,'safe',3)")
        .execute(&pool).await?;
    let other = infrastructure::balances(&pool, 2, 3).await.unwrap();
    assert_eq!(other, [("USD".to_owned(), CurrencyAmount(8000))]);
    let response = safe(
        State(register(pool.clone())),
        Extension(actor(1, false, false, Some("3"))),
        RawQuery(Some("location_id=3".into())),
    )
    .await
    .unwrap_err();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({"message":"Failed to list safe balances"})
    );
    let error = infrastructure::balances(&pool, 1, 3).await.unwrap_err();
    assert_eq!(
        movement_error_detail(&error),
        "cannot decode column balance"
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn safe_reads_require_cash_view_at_the_requested_location() -> sqlx::Result<()> {
    let pool = safe_pool().await?;
    sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id)
        VALUES (1,3,6,7,'drop',4,'USD','drawer',6,'safe',3),
               (2,4,7,8,'drop',8,'USD','drawer',7,'safe',4)")
        .execute(&pool).await?;
    let register = register(pool);
    let read = |user, id: i64| {
        safe(
            State(register.clone()),
            Extension(user),
            RawQuery(Some(format!("location_id={id}"))),
        )
    };
    let member = actor(1, false, false, Some("2"));
    let owner = actor(1, true, false, None);
    for (user, id, amount) in [
        (owner, 3, 4),
        (actor(1, false, true, None), 3, 4),
        (actor(1, false, false, Some("")), 3, 4),
        (actor(1, false, false, Some("3")), 3, 4),
        (actor(2, true, false, None), 4, 8),
    ] {
        let response = read(user, id).await.unwrap();
        let bytes = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let data: ListSafeBalancesResponse = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(data.balances[0].amount, f64::from(amount));
    }
    let empty = read(member, 2).await.unwrap();
    assert_eq!(empty.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(empty.into_body(), 4096).await.unwrap();
    let data: ListSafeBalancesResponse = serde_json::from_slice(&bytes).unwrap();
    assert!(data.balances.is_empty());
    Ok(())
}
