use super::*;
use serde_json::Value;

struct Quiet;
#[async_trait::async_trait]
impl OrderObserver for Quiet {
    async fn changed(&self, _: i64, _: i64) {}
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        panic!("unexpected ticket")
    }
}

// Behind the real idempotency middleware, which must leave refunds to the stored key.
fn refund_app(pool: &MySqlPool) -> Router {
    use onion_platform::idempotency::{idempotency_middleware, IdempotencyState};
    router(
        Orders {
            repository: Arc::new(SqlOrders(pool.clone())),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        Arc::new(Tenant),
        Arc::new(Quiet),
        Arc::new(Gate::new("test", Arc::new(NoAccess))),
    )
    .layer(axum::middleware::from_fn_with_state(
        Arc::new(IdempotencyState::new(None)),
        idempotency_middleware,
    ))
}

fn member(business: i64, role: &str) -> AuthUser {
    let mut user = cashier(business, if role == "manager" { "cashier" } else { role });
    if role == "cashier" {
        let access = user.effective_access.as_mut().unwrap();
        access.apps[0].permissions = vec!["pos:orders:create".into()];
        access.apps[0]
            .permission_scopes
            .retain(|permission, _| permission == "pos:orders:create");
    }
    user
}

async fn refund(
    app: &Router,
    user: AuthUser,
    order: i64,
    key: Option<&str>,
    amount: f64,
) -> (StatusCode, Value) {
    let path = format!("/pos/orders/refunds/v1/orders/{order}/refund");
    refund_at(app, user, path, key, amount).await
}

async fn refund_at(
    app: &Router,
    user: AuthUser,
    path: String,
    key: Option<&str>,
    amount: f64,
) -> (StatusCode, Value) {
    let mut request = Request::post(path);
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    let response = app
        .clone()
        .layer(Extension(user))
        .oneshot(
            request
                .body(Body::from(
                    serde_json::json!({"amount":amount,"reason":"returned"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn place(
    pool: &MySqlPool,
    business: i64,
    session: Option<i64>,
    location: i64,
) -> sqlx::Result<i64> {
    let id = order(pool, business, session, true).await?;
    sqlx::query("UPDATE pos_orders SET location_id=? WHERE business_id=? AND id=?")
        .bind(location)
        .bind(business)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(id)
}

async fn drawer(pool: &MySqlPool, business: i64, staff: i64, location: i64) -> sqlx::Result<i64> {
    let id = sqlx::query(
        "INSERT INTO pos_sessions(owner_id,business_id,staff_id,location_id) VALUES(?,?,?,?)",
    )
    .bind(business)
    .bind(business)
    .bind(staff)
    .bind(location)
    .execute(pool)
    .await?
    .last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn refunds(pool: &MySqlPool, business: i64, order: i64) -> sqlx::Result<(i64, String)> {
    sqlx::query_as(
        "SELECT COUNT(*),CAST(COALESCE(SUM(amount),0) AS CHAR) FROM pos_refunds WHERE business_id=? AND order_id=?",
    )
    .bind(business)
    .bind(order)
    .fetch_one(pool)
    .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn refund_entry_pays_cash_once_from_an_open_drawer_at_the_order_location() -> sqlx::Result<()>
{
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let other = business + 1;
    let app = refund_app(&pool);
    let till = drawer(&pool, business, business, 1).await?;
    let sale = place(&pool, business, Some(till), 1).await?;
    let foreign = place(&pool, other, Some(drawer(&pool, other, other, 1).await?), 1).await?;
    let conflict = "Open a register at this location to refund cash";

    // Another business sees neither order, whichever side asks.
    for (user, id) in [
        (member(other, "owner"), sale),
        (member(business, "owner"), foreign),
    ] {
        let (status, _) = refund(&app, user, id, Some("cross"), 1.).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    // The refund permission decides, and the key is required once allowed.
    let (status, _) = refund(&app, member(business, "cashier"), sale, Some("no"), 1.).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = refund(&app, member(business, "manager"), sale, None, 1.).await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);
    assert_eq!(refunds(&pool, business, sale).await?.0, 0);
    let mut first = Value::Null;
    for role in ["owner", "admin", "manager"] {
        let (status, body) = refund(&app, member(business, role), sale, Some(role), 2.).await;
        assert_eq!(status, StatusCode::OK, "{role}");
        if role == "owner" {
            first = body["refund_id"].clone();
        }
    }

    // A retried or double-submitted refund pays once and answers the same id.
    let (status, body) = refund(&app, member(business, "manager"), sale, Some("owner"), 2.).await;
    assert_eq!(
        (status, body["refund_id"].clone()),
        (StatusCode::OK, first.clone())
    );
    let (status, body) = refund(&app, member(business, "manager"), sale, Some("owner"), 3.).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("This refund key was already used for a different refund")
        )
    );
    let (a, b) = tokio::join!(
        refund(&app, member(business, "manager"), sale, Some("twice"), 1.),
        refund(&app, member(business, "manager"), sale, Some("twice"), 1.),
    );
    assert_eq!((a.0, b.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(a.1["refund_id"], b.1["refund_id"]);
    assert_eq!(refunds(&pool, business, sale).await?, (4, "7.00".into()));

    // The rest flips the order to refunded; the drawer counted every refund.
    let (status, _) = refund(&app, member(business, "manager"), sale, Some("rest"), 13.).await;
    assert_eq!(status, StatusCode::OK);
    let (state, counted, restocks): (String, String, i64) = sqlx::query_as(
        "SELECT o.status,CAST(s.total_refunds AS CHAR),
          (SELECT COUNT(*) FROM pos_outbox f WHERE f.business_id=o.business_id AND f.subject_id=o.id
             AND f.event_type='pos_order_refunded')
         FROM pos_orders o JOIN pos_sessions s ON s.business_id=o.business_id AND s.id=?
         WHERE o.business_id=? AND o.id=?",
    )
    .bind(till)
    .bind(business)
    .bind(sale)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        (state.as_str(), counted.as_str(), restocks),
        ("refunded", "20.00", 1)
    );

    // Approving or overriding a refund runs the same payout, so it needs a key too.
    for action in ["approve", "override"] {
        let second = place(&pool, business, Some(till), 1).await?;
        let path = format!("/pos/orders/{second}/refund/{action}");
        let owner = || member(business, "owner");
        let (status, _) = refund_at(&app, owner(), path.clone(), None, 5.).await;
        assert_eq!(status, StatusCode::PRECONDITION_REQUIRED, "{action}");
        let (a, b) = tokio::join!(
            refund_at(&app, owner(), path.clone(), Some(action), 5.),
            refund_at(&app, owner(), path.clone(), Some(action), 5.),
        );
        let (c, _) = refund_at(&app, owner(), path.clone(), Some(action), 5.).await;
        assert_eq!(
            (a.0, b.0, c),
            (StatusCode::OK, StatusCode::OK, StatusCode::OK)
        );
        assert_eq!(a.1["refund_id"], b.1["refund_id"]);
        assert_eq!(refunds(&pool, business, second).await?, (1, "5.00".into()));
    }

    // Cash never leaves a drawer at another location.
    let away = place(
        &pool,
        business,
        Some(drawer(&pool, business, other, 2).await?),
        2,
    )
    .await?;
    let (status, body) = refund(&app, member(business, "owner"), away, Some("away"), 5.).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (StatusCode::CONFLICT, Some(conflict))
    );

    // Nor from a closed drawer, nor with no drawer at all; a replay still answers.
    let late = place(&pool, business, Some(till), 1).await?;
    let loose = place(&pool, business, None, 1).await?;
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(till)
    .execute(&pool)
    .await?;
    for (id, key) in [(late, "late"), (loose, "loose")] {
        let (status, body) = refund(&app, member(business, "owner"), id, Some(key), 5.).await;
        assert_eq!(
            (status, body["message"].as_str()),
            (StatusCode::CONFLICT, Some(conflict))
        );
    }
    let (status, body) = refund(&app, member(business, "owner"), sale, Some("owner"), 2.).await;
    assert_eq!((status, body["refund_id"].clone()), (StatusCode::OK, first));
    for id in [away, late, loose] {
        assert_eq!(refunds(&pool, business, id).await?.0, 0);
    }
    assert_eq!(refunds(&pool, other, foreign).await?.0, 0);

    let mut cleanup = pool.begin().await?;
    for tenant in [business, other] {
        for table in [
            "pos_refunds",
            "pos_audit_log",
            "pos_outbox",
            "pos_orders",
            "pos_sessions",
        ] {
            sqlx::query(&format!("DELETE FROM {table} WHERE business_id=?"))
                .bind(tenant)
                .execute(&mut *cleanup)
                .await?;
        }
    }
    cleanup.commit().await?;
    Ok(())
}
