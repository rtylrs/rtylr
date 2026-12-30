use super::*;
use crate::{
    application::{
        resume::{Change, Gate},
        Repository,
    },
    domain::{
        cash::Payment,
        resume::Failure,
        settlement::{PaymentRequest, Refund, Reversal, Settlement},
    },
    infrastructure::SqlOrders,
};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use sqlx::MySqlPool;
use std::time::Duration;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}

fn cashier(business: i64, role: &str) -> AuthUser {
    let permissions: Vec<String> = if role == "cashier" {
        ["pos:orders:create", "pos:orders:refund"]
            .map(String::from)
            .into()
    } else {
        vec![]
    };
    AuthUser {
        business_id: business,
        user_id: business,
        effective_access: Some(EffectiveAccess {
            business_id: business,
            is_owner: role == "owner",
            is_admin: role == "admin",
            apps: vec![EffectiveAppAccess {
                app_id: "pos".into(),
                licensed: true,
                has_access: true,
                permission_scopes: permissions
                    .iter()
                    .map(|p| {
                        (
                            p.clone(),
                            vec![Scope {
                                scope_type: "pos_location".into(),
                                id: "1".into(),
                            }],
                        )
                    })
                    .collect(),
                permissions,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn open_session(pool: &MySqlPool, business: i64) -> sqlx::Result<i64> {
    let id = sqlx::query("INSERT INTO pos_sessions(owner_id,business_id,staff_id) VALUES(?,?,?)")
        .bind(business)
        .bind(business)
        .bind(business)
        .execute(pool)
        .await?
        .last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn order(
    pool: &MySqlPool,
    business: i64,
    session: Option<i64>,
    paid: bool,
) -> sqlx::Result<i64> {
    let id=sqlx::query("INSERT INTO pos_orders (owner_id,business_id,session_id,order_number,status,total,payment_status,amount_paid)
        VALUES (?,?,?,UUID(),?,20,?,?)")
        .bind(business).bind(business).bind(session).bind(if paid {"paid"} else {"pending"})
        .bind(if paid {"paid"} else {"unpaid"}).bind(if paid {20} else {0})
        .execute(pool).await?.last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn post(app: Router, user: AuthUser, path: String, body: &'static str) -> StatusCode {
    app.layer(Extension(user))
        .oneshot(
            Request::post(path)
                .header("Idempotency-Key", uuid::Uuid::new_v4().to_string())
                .body(Body::from(body))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

fn settlement_app(repo: Arc<SqlOrders>, gate: Arc<Gate>) -> Router {
    let backplane = onion_platform::backplane::Backplane::from_env().unwrap();
    assert!(!backplane.redis_configured());
    router(
        Orders {
            repository: repo,
            backplane: Arc::new(backplane),
        },
        Arc::new(Tenant),
        Arc::new(NoTickets),
        gate,
    )
}

#[tokio::test]
#[ignore = "requires migrated MySQL and performance_schema lock visibility"]
async fn cash_settlement_waits_for_close_and_rechecks_the_exact_session() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let session = open_session(&pool, business).await?;
    let sale = order(&pool, business, Some(session), false).await?;
    let paid = order(&pool, business, Some(session), true).await?;
    let payment = format!("/pos/orders/payments/v1/orders/{sale}/payment");
    let refund = format!("/pos/orders/refunds/v1/orders/{paid}/refund");
    let mixed = r#"{"payment_method":"card","amount_paid":20,"cash_amount":5}"#;
    let returned = r#"{"amount":20,"reason":"returned"}"#;
    let gate = Arc::new(Gate::new("test", Arc::new(NoAccess)));
    let repo = Arc::new(SqlOrders(pool.clone()));
    let app = settlement_app(repo.clone(), gate.clone());
    let scope = onion_platform::auth::PosLocationScope::BusinessWide;
    let cash = Payment {
        order_id: order(&pool, business, Some(session), false).await?,
        payment_method: "cash".into(),
        amount_paid: Some(20.),
        ..Default::default()
    };
    sqlx::query("UPDATE pos_sessions SET location_id=1 WHERE business_id=? AND id=?")
        .bind(business)
        .bind(session)
        .execute(&pool)
        .await?;
    sqlx::query("UPDATE pos_orders SET location_id=1 WHERE business_id=? AND session_id=?")
        .bind(business)
        .bind(session)
        .execute(&pool)
        .await?;
    assert!(matches!(
        repo.pay(business, business, PaymentRequest::Standard(&cash, &scope)).await,
        Ok(Settlement::Recorded(Some(id))) if id == session
    ));
    let mut close = pool.begin().await?;
    let blocker:i64=sqlx::query_scalar("SELECT CAST(CONNECTION_ID() AS SIGNED) FROM pos_sessions WHERE business_id=? AND id=? FOR UPDATE")
        .bind(business).bind(session).fetch_one(&mut *close).await?;
    let user = cashier(business, "cashier");
    let timeout_pool = sqlx::mysql::MySqlPoolOptions::new()
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET SESSION innodb_lock_wait_timeout=1")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    let timeout_app = settlement_app(Arc::new(SqlOrders(timeout_pool)), gate.clone());
    let (pay_status, refund_status) = tokio::join!(
        post(timeout_app.clone(), user.clone(), payment.clone(), mixed),
        post(timeout_app, user.clone(), refund.clone(), returned),
    );
    assert_eq!(
        (pay_status, refund_status),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            StatusCode::INTERNAL_SERVER_ERROR
        )
    );
    let unchanged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_orders o WHERE o.business_id=?
          AND ((o.id=? AND o.payment_status='unpaid') OR (o.id=? AND o.payment_status='paid'))
          AND NOT EXISTS (SELECT 1 FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id)
          AND NOT EXISTS (SELECT 1 FROM pos_outbox f WHERE f.business_id=o.business_id AND f.subject_type='pos_order' AND f.subject_id=o.id)"
    )
    .bind(business)
    .bind(sale)
    .bind(paid)
    .fetch_one(&pool)
    .await?;
    assert_eq!(unchanged, 2);

    let pay_task = tokio::spawn(post(app.clone(), user.clone(), payment.clone(), mixed));
    let refund_task = tokio::spawn(post(app.clone(), user.clone(), refund.clone(), returned));
    tokio::time::timeout(Duration::from_secs(5),async {
        loop {
            let waiting:i64=sqlx::query_scalar("SELECT COUNT(DISTINCT w.REQUESTING_THREAD_ID)
                FROM performance_schema.data_lock_waits w
                JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID
                JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.REQUESTING_ENGINE_LOCK_ID
                WHERE t.PROCESSLIST_ID=? AND l.OBJECT_SCHEMA=DATABASE() AND l.OBJECT_NAME='pos_sessions'")
                .bind(blocker).fetch_one(&pool).await.unwrap();
            if waiting == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }).await.expect("both writers must wait on the session before writing");
    sqlx::query("UPDATE pos_sessions SET status='closed' WHERE business_id=? AND id=?")
        .bind(business)
        .bind(session)
        .execute(&mut *close)
        .await?;
    close.commit().await?;
    assert_eq!(pay_task.await.unwrap(), StatusCode::BAD_REQUEST);
    assert_eq!(refund_task.await.unwrap(), StatusCode::CONFLICT);
    for role in ["owner", "admin", "cashier", "unprivileged"] {
        for (path, body, closed) in [
            (&payment, mixed, StatusCode::BAD_REQUEST),
            (&refund, returned, StatusCode::CONFLICT),
        ] {
            let expected = if role == "unprivileged" {
                StatusCode::FORBIDDEN
            } else {
                closed
            };
            assert_eq!(
                post(app.clone(), cashier(business, role), path.clone(), body).await,
                expected
            );
        }
    }
    for action in ["approve", "override"] {
        assert_eq!(
            post(
                app.clone(),
                cashier(business, "owner"),
                format!("/pos/orders/{paid}/refund/{action}"),
                returned
            )
            .await,
            StatusCode::CONFLICT
        );
    }
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pos_refunds WHERE business_id=? AND order_id=?")
            .bind(business)
            .bind(paid)
            .fetch_one(&pool)
            .await?;
    assert_eq!(count, 0);
    let mut p = Payment {
        order_id: sale,
        payment_method: "card".into(),
        amount_paid: Some(20.),
        ..Default::default()
    };
    assert!(matches!(
        repo.pay(business, business, PaymentRequest::Standard(&p, &scope)).await,
        Ok(Settlement::Recorded(Some(id))) if id == session
    ));
    p.payment_method = "cash".into();
    assert!(matches!(
        repo.pay(business, business, PaymentRequest::Standard(&cash, &scope))
            .await,
        Err(Failure::Conflict(_))
    ));
    let refund_change = |business, user, id| Change {
        business,
        user,
        id,
        gate: &gate,
        token: "",
        edit: Reversal {
            reason: "returned".into(),
            note: String::new(),
            refund: Some(Refund {
                amount: 20.,
                cash: None,
                key: None,
            }),
            approval: "",
            scope: onion_platform::auth::PosLocationScope::BusinessWide,
        },
    };
    assert!(matches!(
        repo.reverse(refund_change(business, &user, sale)).await,
        Ok(Some(_))
    ));
    let mut orders = vec![
        (business, sale),
        (business, paid),
        (business, cash.order_id),
    ];
    for missing in [None, Some(0)] {
        p.order_id = order(&pool, business, missing, false).await?;
        orders.push((business, p.order_id));
        assert!(matches!(
            repo.pay(business, business, PaymentRequest::Standard(&p, &scope))
                .await,
            Ok(Settlement::Recorded(None))
        ));
        // Cash paid with no drawer open still needs one to be handed back.
        assert!(matches!(
            repo.reverse(refund_change(business, &user, p.order_id))
                .await,
            Err(Failure::RefundDrawer)
        ));
    }
    let replacement = open_session(&pool, business).await?;
    sqlx::query("UPDATE pos_sessions SET location_id=1 WHERE business_id=? AND id=?")
        .bind(business)
        .bind(replacement)
        .execute(&pool)
        .await?;
    assert!(matches!(
        repo.reverse(refund_change(business, &user, paid)).await,
        Ok(Some(_))
    ));
    let target: i64 =
        sqlx::query_scalar("SELECT session_id FROM pos_refunds WHERE business_id=? AND order_id=?")
            .bind(business)
            .bind(paid)
            .fetch_one(&pool)
            .await?;
    assert_eq!(target, replacement);
    assert!(matches!(
        repo.reverse(refund_change(business, &user, paid)).await,
        Err(Failure::Invalid(_))
    ));
    p.order_id = order(&pool, business, Some(session), false).await?;
    orders.push((business, p.order_id));
    assert!(matches!(
        repo.pay(business, business, PaymentRequest::Standard(&p, &scope))
            .await,
        Err(Failure::ClosedSession)
    ));
    let other = cashier(business + 1, "owner");
    let foreign_paid = order(&pool, business + 1, Some(replacement), true).await?;
    assert!(matches!(
        repo.reverse(refund_change(business + 1, &other, foreign_paid))
            .await,
        Err(Failure::RefundDrawer)
    ));
    p.order_id = order(&pool, business + 1, Some(replacement), false).await?;
    assert!(matches!(
        repo.pay(
            business + 1,
            other.user_id,
            PaymentRequest::Standard(&p, &scope)
        )
        .await,
        Err(Failure::ClosedSession)
    ));
    orders.extend([
        (other.business_id, foreign_paid),
        (other.business_id, p.order_id),
    ]);

    // One delete at a time: a transaction would hold locks other tests wait for.
    for (tenant, order_id) in orders {
        for statement in [
            "DELETE FROM pos_refunds WHERE business_id=? AND order_id=?",
            "DELETE FROM pos_audit_log WHERE business_id=? AND entity_type='order' AND entity_id=?",
            "DELETE FROM pos_outbox WHERE business_id=? AND subject_type='pos_order' AND subject_id=?",
            "DELETE FROM pos_orders WHERE business_id=? AND id=?",
        ] {
            sqlx::query(statement)
                .bind(tenant)
                .bind(order_id)
                .execute(&pool)
                .await?;
        }
    }
    sqlx::query("DELETE FROM pos_sessions WHERE business_id=? AND id IN (?,?)")
        .bind(business)
        .bind(session)
        .bind(replacement)
        .execute(&pool)
        .await?;
    Ok(())
}
mod cents;
mod customer_spend;
mod gift;
mod lira;
mod marker;
mod online_cash;
mod pin_settings;
mod refund_cash;
mod refund_entry;
mod tender_names;
