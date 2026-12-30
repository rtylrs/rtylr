use super::*;
use onion_platform::idempotency::{idempotency_middleware, IdempotencyState};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Changes(AtomicUsize);
#[async_trait::async_trait]
impl OrderObserver for Changes {
    async fn changed(&self, _: i64, _: i64) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        panic!("unexpected ticket")
    }
}

fn app(pool: &MySqlPool, changes: Arc<Changes>) -> Router {
    let backplane = onion_platform::backplane::Backplane::from_env().unwrap();
    assert!(!backplane.redis_configured());
    router(
        Orders {
            repository: Arc::new(SqlOrders(pool.clone())),
            backplane: Arc::new(backplane),
        },
        Arc::new(Tenant),
        changes,
        Arc::new(Gate::new("test", Arc::new(NoAccess))),
    )
    .layer(axum::middleware::from_fn_with_state(
        Arc::new(IdempotencyState::new(None)),
        idempotency_middleware,
    ))
}

pub(super) async fn pay(
    app: Router,
    user: AuthUser,
    id: i64,
    key: &str,
    lines: Value,
) -> StatusCode {
    send_gift(app, user, id, key, json!({"tenders":lines}))
        .await
        .status()
}

async fn send_gift(app: Router, user: AuthUser, id: i64, key: &str, body: Value) -> Response {
    app.layer(Extension(user))
        .oneshot(
            Request::post(format!("/pos/orders/payments/v2/orders/{id}/payment"))
                .header("Idempotency-Key", key)
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}
pub(super) fn gift(code: &str, cents: i64) -> Value {
    json!({"method":"gift_card","amount_cents":cents.to_string(),"code":code})
}
pub(super) fn cash(cents: i64) -> Value {
    json!({"method":"cash","amount_cents":cents.to_string()})
}
pub(super) async fn card(pool: &MySqlPool, b: i64, amount: i64) -> sqlx::Result<String> {
    let code = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO pos_gift_cards(owner_id,business_id,code,current_balance) VALUES(?,?,?,?)",
    )
    .bind(b)
    .bind(b)
    .bind(&code)
    .bind(amount)
    .execute(pool)
    .await?;
    Ok(code)
}
async fn balance(pool: &MySqlPool, b: i64, code: &str) -> sqlx::Result<String> {
    sqlx::query_scalar(
        "SELECT CAST(current_balance AS CHAR) FROM pos_gift_cards WHERE business_id=? AND code=?",
    )
    .bind(b)
    .bind(code)
    .fetch_one(pool)
    .await
}
async fn cleanup(pool: &MySqlPool, b: i64) -> sqlx::Result<()> {
    use sqlx::Connection;
    let mut conn = pool.acquire().await?;
    // Avoid locking gaps in another test's ledger during cleanup.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *conn)
        .await?;
    let mut tx = conn.begin().await?;
    sqlx::query("DELETE p FROM pos_order_payments p JOIN pos_orders o ON o.id=p.order_id WHERE o.business_id=?")
        .bind(b).execute(&mut *tx).await?;
    for table in [
        "pos_gift_card_transactions",
        "pos_gift_cards",
        "platform_events",
        "pos_outbox",
        "pos_audit_log",
        "pos_orders",
        "pos_sessions",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(b)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_payment_commits_once_and_rechecks_permissions() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let code = card(&pool, b, 20).await?;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let lines = json!([cash(1000), gift(&code, 999), gift(&code.to_uppercase(), 1)]);
    let send = |user, key: &'static str| pay(api.clone(), user, sale, key, lines.clone());
    let user = cashier(b, "owner");
    assert_eq!(send(user.clone(), "attempt").await, StatusCode::OK);
    assert_eq!(
        send(cashier(b, "cashier"), "attempt").await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(send(user.clone(), "attempt").await, StatusCode::OK);
    assert_eq!(send(user.clone(), "new").await, StatusCode::CONFLICT);
    assert_eq!(
        pay(
            api.clone(),
            user,
            sale,
            "attempt",
            json!([gift(&code, 2000)])
        )
        .await,
        StatusCode::CONFLICT
    );
    assert_eq!(balance(&pool, b, &code).await?, "10.00");
    assert_eq!(changes.0.load(Ordering::SeqCst), 1);
    let paid:(String,String,String)=sqlx::query_as("SELECT payment_status,payment_method,CAST(cash_amount AS CHAR) FROM pos_orders WHERE business_id=? AND id=?").bind(b).bind(sale).fetch_one(&pool).await?;
    assert_eq!(paid, ("paid".into(), "cash".into(), "10.00".into()));
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_tenders_fail_closed_and_roll_back_all_cards() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::default());
    let sale = order(&pool, b, None, false).await?;
    let code = card(&pool, b, 20).await?;
    let other = card(&pool, b, 5).await?;
    let foreign = card(&pool, b + 1, 20).await?;
    let user = cashier(b, "admin");
    let attempt = |lines| pay(api.clone(), user.clone(), sale, "try", lines);
    assert_eq!(
        pay(
            api.clone(),
            user.clone(),
            sale,
            "",
            json!([gift(&code, 2000)])
        )
        .await,
        StatusCode::PRECONDITION_REQUIRED
    );
    for bad in [
        json!([]),
        json!([cash(2000)]),
        json!([gift(&code, 0), cash(2000)]),
        json!([gift(&code, 1999)]),
        json!([gift(&code, 2000), cash(1)]),
        json!([gift("", 2000)]),
        json!([gift(&foreign, 2000)]),
        json!([gift(&code,500),{"method":"on_account","amount_cents":"1500"}]),
        json!(vec![gift(&code, 100); 11]),
    ] {
        assert_eq!(attempt(bad.clone()).await, StatusCode::BAD_REQUEST, "{bad}");
    }
    let lines = json!([gift(&code, 2000)]);
    assert_eq!(
        pay(
            api.clone(),
            cashier(b + 1, "owner"),
            sale,
            "try",
            lines.clone()
        )
        .await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        pay(
            api.clone(),
            cashier(b, "unprivileged"),
            sale,
            "try",
            lines.clone()
        )
        .await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        attempt(json!([gift(&other, 600), gift(&code, 1400)])).await,
        StatusCode::CONFLICT
    );
    assert_eq!(balance(&pool, b, &code).await?, "20.00");
    assert_eq!(balance(&pool, b, &other).await?, "5.00");
    assert_eq!(balance(&pool, b + 1, &foreign).await?, "20.00");
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pos_gift_card_transactions WHERE business_id=?")
            .bind(b)
            .fetch_one(&pool)
            .await?;
    assert_eq!(count, 0);
    assert_eq!(attempt(lines).await, StatusCode::OK);
    let method: String =
        sqlx::query_scalar("SELECT payment_method FROM pos_orders WHERE business_id=? AND id=?")
            .bind(b)
            .bind(sale)
            .fetch_one(&pool)
            .await?;
    assert_eq!(method, "split");
    cleanup(&pool, b + 1).await?;
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_gift_attempt_cannot_pay_another_order_or_redeem_again() -> sqlx::Result<()> {
    use onion_pos_gift_cards::{
        application::GiftCardRepository,
        domain::{GiftCardError, RedeemInput},
        infrastructure::SqlxGiftCardRepository,
    };
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::default());
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let second = order(&pool, b, Some(session), false).await?;
    let first_card = card(&pool, b, 20).await?;
    let second_card = card(&pool, b, 20).await?;
    let user = gift_cashier(b, None, None);
    let make = |id, code: &str| {
        pay(
            api.clone(),
            user.clone(),
            id,
            "same",
            json!([gift(code,500),{"method":"card","amount_cents":"1500"}]),
        )
    };
    let (left, right) = tokio::join!(make(sale, &first_card), make(second, &second_card));
    let (paid, unpaid, used, unused) = if left == StatusCode::OK {
        assert_eq!(right, StatusCode::CONFLICT);
        (sale, second, &first_card, &second_card)
    } else {
        assert_eq!((left, right), (StatusCode::CONFLICT, StatusCode::OK));
        (second, sale, &second_card, &first_card)
    };
    assert_eq!(balance(&pool, b, used).await?, "15.00");
    assert_eq!(balance(&pool, b, unused).await?, "20.00");
    let rows:(i64,i64,i64,i64)=sqlx::query_as("SELECT
        (SELECT COUNT(*) FROM pos_gift_card_transactions WHERE business_id=?),
        (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=? AND action='gift_card.settled'),
        (SELECT COUNT(*) FROM pos_outbox WHERE business_id=? AND event_type='pos_order_paid'),
        (SELECT COUNT(*) FROM pos_orders WHERE business_id=? AND payment_method='card' AND payment_status='paid')")
        .bind(b).bind(b).bind(b).bind(b).fetch_one(&pool).await?;
    assert_eq!(rows, (1, 1, 1, 1));
    let legacy = SqlxGiftCardRepository::new(pool.clone());
    let debit = RedeemInput {
        order_id: paid,
        code: unused.clone(),
        amount: 1.0,
    };
    assert!(matches!(
        legacy.redeem_for_order(b, b, &debit).await,
        Err(GiftCardError::InvalidOrder)
    ));
    // Simulate a debit from an earlier client, before a drawer was linked.
    sqlx::query("UPDATE pos_orders SET session_id=NULL WHERE business_id=? AND id=?")
        .bind(b)
        .bind(unpaid)
        .execute(&pool)
        .await?;
    legacy
        .redeem_for_order(
            b,
            b,
            &RedeemInput {
                order_id: unpaid,
                ..debit
            },
        )
        .await
        .unwrap();
    sqlx::query("UPDATE pos_orders SET session_id=? WHERE business_id=? AND id=?")
        .bind(session)
        .bind(b)
        .bind(unpaid)
        .execute(&pool)
        .await?;
    assert_eq!(
        pay(
            api.clone(),
            user.clone(),
            unpaid,
            "fresh",
            json!([gift(used, 2000)])
        )
        .await,
        StatusCode::CONFLICT
    );
    let v1 = settlement_app(
        Arc::new(SqlOrders(pool.clone())),
        Arc::new(Gate::new("test", Arc::new(NoAccess))),
    );
    assert_eq!(
        post(
            v1,
            user,
            format!("/pos/orders/payments/v1/orders/{unpaid}/payment"),
            r#"{"payment_method":"cash","amount_paid":20}"#
        )
        .await,
        StatusCode::CONFLICT
    );
    assert_eq!(balance(&pool, b, unused).await?, "19.00");
    cleanup(&pool, b).await
}

pub(super) async fn waiting_on(pool: &MySqlPool, table: &str, blocker: i64) -> sqlx::Result<()> {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM performance_schema.data_lock_waits w
                JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.REQUESTING_ENGINE_LOCK_ID
                JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID WHERE l.OBJECT_SCHEMA=DATABASE() AND l.OBJECT_NAME=? AND t.PROCESSLIST_ID=?",
            )
            .bind(table).bind(blocker)
            .fetch_one(pool)
            .await?;
            if waiting > 0 {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .expect("writer must reach its database lock")
}

#[tokio::test]
#[ignore = "requires migrated MySQL and performance_schema"]
async fn gift_with_cash_serializes_close_and_legacy_redeem() -> sqlx::Result<()> {
    use onion_pos_gift_cards::{
        application::GiftCardRepository,
        domain::{GiftCardError, RedeemInput},
        infrastructure::SqlxGiftCardRepository,
    };
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::default());
    let code = card(&pool, b, 20).await?;
    let spare = card(&pool, b, 20).await?;
    for close_first in [true, false] {
        let session = open_session(&pool, b).await?;
        let sale = order(&pool, b, Some(session), false).await?;
        let mut blocker = pool.begin().await?;
        let blocker_id: i64 = sqlx::query_scalar("SELECT CAST(CONNECTION_ID() AS SIGNED)")
            .fetch_one(&mut *blocker)
            .await?;
        if close_first {
            sqlx::query("UPDATE pos_sessions SET status='closed' WHERE business_id=? AND id=?")
                .bind(b)
                .bind(session)
                .execute(&mut *blocker)
                .await?;
        } else {
            sqlx::query("SELECT id FROM pos_gift_cards WHERE business_id=? AND code=? FOR UPDATE")
                .bind(b)
                .bind(&code)
                .fetch_one(&mut *blocker)
                .await?;
        }
        let lines = json!([cash(1500), gift(&code, 500)]);
        let task = tokio::spawn(pay(
            api.clone(),
            cashier(b, "owner"),
            sale,
            "cash",
            lines.clone(),
        ));
        waiting_on(
            &pool,
            if close_first {
                "pos_sessions"
            } else {
                "pos_gift_cards"
            },
            blocker_id,
        )
        .await?;
        let payment_id:i64 = sqlx::query_scalar("SELECT CAST(requester.PROCESSLIST_ID AS SIGNED)
            FROM performance_schema.data_lock_waits w JOIN performance_schema.threads t ON t.THREAD_ID=w.BLOCKING_THREAD_ID
            JOIN performance_schema.threads requester ON requester.THREAD_ID=w.REQUESTING_THREAD_ID WHERE t.PROCESSLIST_ID=? LIMIT 1")
            .bind(blocker_id).fetch_one(&pool).await?;
        let legacy = SqlxGiftCardRepository::new(pool.clone());
        let input = RedeemInput {
            order_id: sale,
            code: spare.clone(),
            amount: 1.0,
        };
        let separate = tokio::spawn(async move { legacy.redeem_for_order(b, b, &input).await });
        waiting_on(&pool, "pos_orders", payment_id).await?;
        if close_first {
            blocker.commit().await?;
            assert_eq!(task.await.unwrap(), StatusCode::BAD_REQUEST);
            assert_eq!(balance(&pool, b, &code).await?, "20.00");
        } else {
            let other = pool.clone();
            let close = tokio::spawn(async move {
                sqlx::query("UPDATE pos_sessions SET status='closed' WHERE business_id=? AND id=?")
                    .bind(b)
                    .bind(session)
                    .execute(&other)
                    .await
            });
            waiting_on(&pool, "pos_sessions", payment_id).await?;
            blocker.commit().await?;
            assert_eq!(task.await.unwrap(), StatusCode::OK);
            close.await.unwrap()?;
            assert_eq!(
                pay(api.clone(), cashier(b, "owner"), sale, "cash", lines).await,
                StatusCode::OK
            );
            assert_eq!(balance(&pool, b, &code).await?, "15.00");
        }
        assert!(matches!(
            separate.await.unwrap(),
            Err(GiftCardError::InvalidOrder)
        ));
        assert_eq!(balance(&pool, b, &spare).await?, "20.00");
    }
    cleanup(&pool, b).await
}

fn gift_cashier(b: i64, order: Option<i64>, gift: Option<i64>) -> AuthUser {
    let mut user = cashier(b, "cashier");
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permissions.push("pos:gift_cards:manage".into());
    for (permission, location) in [
        ("pos:orders:create", order),
        ("pos:gift_cards:manage", gift),
    ] {
        app.permission_scopes.insert(
            permission.into(),
            location
                .into_iter()
                .map(|id| Scope {
                    scope_type: "pos_location".into(),
                    id: id.to_string(),
                })
                .collect(),
        );
    }
    user
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_location_requires_both_grants_on_debit_and_replay() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::new(Changes::default()));
    for (location, branch) in [
        (Some(1), Some(2)),
        (None, Some(1)),
        (Some(0), Some(1)),
        (None, None),
    ] {
        let sale = order(&pool, b, None, false).await?;
        sqlx::query("UPDATE pos_orders SET location_id=?,branch_id=? WHERE business_id=? AND id=?")
            .bind(location)
            .bind(branch)
            .bind(b)
            .bind(sale)
            .execute(&pool)
            .await?;
        let code = card(&pool, b, 20).await?;
        let key = sale.to_string();
        let send = |user| pay(api.clone(), user, sale, &key, json!([gift(&code, 2000)]));
        let allowed = branch.map(|_| 1);
        let denied = if allowed.is_some() { Some(2) } else { Some(1) };
        for replay in [false, true] {
            for (orders, gifts) in [
                (denied, None),
                (None, denied),
                (allowed, denied),
                (denied, allowed),
            ] {
                assert_eq!(
                    send(gift_cashier(b, orders, gifts)).await,
                    StatusCode::FORBIDDEN
                );
            }
            assert_eq!(
                balance(&pool, b, &code).await?,
                if replay { "0.00" } else { "20.00" }
            );
            assert_eq!(
                send(gift_cashier(b, allowed, allowed)).await,
                StatusCode::OK
            );
        }
        for user in [
            gift_cashier(b, None, None),
            gift_cashier(b, allowed, None),
            gift_cashier(b, None, allowed),
            cashier(b, "owner"),
            cashier(b, "admin"),
        ] {
            assert_eq!(send(user).await, StatusCode::OK);
        }
    }
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_sales_count_exact_card_subtotals_and_preserve_legacy_orders() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::new(Changes::default()));
    let session = open_session(&pool, b).await?;
    let code = card(&pool, b, 40).await?;
    let legacy = order(&pool, b, Some(session), true).await?;
    sqlx::query("UPDATE pos_orders SET payment_method='card' WHERE business_id=? AND id=?")
        .bind(b)
        .bind(legacy)
        .execute(&pool)
        .await?;
    let stale = order(&pool, b, Some(session), false).await?;
    sqlx::query("INSERT INTO pos_order_payments(order_id,method,amount) SELECT id,'card',3 FROM pos_orders WHERE business_id=? AND id IN (?,?)")
        .bind(b).bind(legacy).bind(stale).execute(&pool).await?;
    let credit = |cents: i64| json!({"method":"card","amount_cents":cents.to_string()});
    for ((lines, (sales, cash, card)), count) in [
        (
            json!([credit(1000), credit(500), gift(&code, 500)]),
            ("40.00", "0.00", "35.00"),
        ),
        (
            json!([gift(&code, 1500), credit(500)]),
            ("60.00", "0.00", "40.00"),
        ),
        (
            json!([cash(1200), gift(&code, 550), credit(250)]),
            ("80.00", "12.00", "42.50"),
        ),
    ]
    .into_iter()
    .zip(2..)
    {
        let sale = order(&pool, b, Some(session), false).await?;
        assert_eq!(
            pay(
                api.clone(),
                cashier(b, "owner"),
                sale,
                &sale.to_string(),
                lines
            )
            .await,
            StatusCode::OK
        );
        let actual:(String,String,String,i32)=sqlx::query_as("SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),CAST(total_card_sales AS CHAR),total_orders FROM pos_sessions WHERE business_id=? AND id=?")
            .bind(b).bind(session).fetch_one(&pool).await?;
        assert_eq!(actual, (sales.into(), cash.into(), card.into(), count));
    }
    assert_eq!(
        pay(
            api,
            cashier(b, "owner"),
            stale,
            "stale",
            json!([gift(&code, 500), cash(1500)])
        )
        .await,
        StatusCode::CONFLICT
    );
    assert_eq!(balance(&pool, b, &code).await?, "14.50");
    let rows: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),COUNT(reference),COUNT(card_last4),COUNT(gift_card_code)
        FROM pos_order_payments p JOIN pos_orders o ON o.id=p.order_id WHERE o.business_id=?",
    )
    .bind(b)
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, (9, 0, 0, 0));
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_refunds_never_pay_out_or_restock_on_any_route() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let code = card(&pool, b, 20).await?;
    assert_eq!(
        pay(
            api.clone(),
            cashier(b, "owner"),
            sale,
            "payment",
            json!([cash(1500), gift(&code, 500)])
        )
        .await,
        StatusCode::OK
    );
    for path in [
        format!("/pos/orders/refunds/v1/orders/{sale}/refund"),
        format!("/pos/orders/{sale}/refund/approve"),
        format!("/pos/orders/{sale}/refund/override"),
    ] {
        for amount in [5, 20] {
            let response = api
                .clone()
                .layer(Extension(cashier(b, "owner")))
                .oneshot(
                    Request::post(&path)
                        .header("Idempotency-Key", uuid::Uuid::new_v4().to_string())
                        .body(Body::from(
                            json!({"reason":"returned","amount":amount}).to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::CONFLICT);
            let bytes = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            let body: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["message"], "Gift card payments cannot be refunded");
        }
    }
    let state: (String, String, String, i64, i64, i64, i64) = sqlx::query_as(
        "SELECT o.status,o.payment_status,CAST(s.total_refunds AS CHAR),
      (SELECT COUNT(*) FROM pos_refunds WHERE business_id=o.business_id),
      (SELECT COUNT(*) FROM pos_audit_log WHERE business_id=o.business_id),
      (SELECT COUNT(*) FROM pos_outbox WHERE business_id=o.business_id),
      (SELECT COUNT(*) FROM pos_gift_card_transactions WHERE business_id=o.business_id)
      FROM pos_orders o JOIN pos_sessions s ON s.business_id=o.business_id AND s.id=o.session_id
      WHERE o.business_id=? AND o.id=?",
    )
    .bind(b)
    .bind(sale)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        state,
        ("paid".into(), "paid".into(), "0.00".into(), 0, 1, 1, 1)
    );
    assert_eq!(balance(&pool, b, &code).await?, "15.00");
    assert_eq!(changes.0.load(Ordering::SeqCst), 1);
    cleanup(&pool, b).await
}

async fn payment_response(api: &Router, user: AuthUser, sale: i64, code: Option<&str>) -> Response {
    let (version, body, key) = match code {
        Some(code) => (
            "v2",
            json!({"tenders":[cash(1000),gift(code,1000)]}),
            sale.to_string(),
        ),
        None => (
            "v1",
            json!({"payment_method":"card","amount_paid":20,"cash_amount":5}),
            uuid::Uuid::new_v4().to_string(),
        ),
    };
    api.clone()
        .layer(Extension(user))
        .oneshot(
            Request::post(format!(
                "/pos/orders/payments/{version}/orders/{sale}/payment"
            ))
            .header("Idempotency-Key", key)
            .body(Body::from(body.to_string()))
            .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn cash_payment_requires_the_order_location_and_its_drawer() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let session = open_session(&pool, b).await?;
    let foreign = open_session(&pool, b + 1).await?;
    let card = card(&pool, b, 100).await?;
    for code in [None, Some(card.as_str())] {
        let sale = order(&pool, b, Some(session), false).await?;
        let send = |user| payment_response(&api, user, sale, code);
        let scoped = gift_cashier(b, Some(1), Some(1));
        let mut revoked = scoped.clone();
        revoked.effective_access.as_mut().unwrap().apps[0]
            .permission_scopes
            .remove("pos:orders:create");
        let mut wrong_business = scoped.clone();
        wrong_business
            .effective_access
            .as_mut()
            .unwrap()
            .business_id = b + 1;
        let (one, two) = (Some(1), Some(2));
        let denied = StatusCode::FORBIDDEN;
        let invalid = StatusCode::BAD_REQUEST;
        for (location, branch, drawer, register, user, expected) in [
            (one, two, two, session, scoped.clone(), invalid),
            (one, None, None, session, cashier(b, "owner"), invalid),
            (None, None, one, session, cashier(b, "admin"), invalid),
            (None, None, None, session, scoped.clone(), denied),
            (two, one, two, session, scoped.clone(), denied),
            (one, None, one, session, revoked, denied),
            (one, None, one, session, wrong_business, denied),
            (one, None, one, session, cashier(b, "unprivileged"), denied),
            (one, None, one, foreign, cashier(b, "owner"), invalid),
            (one, None, one, -1, cashier(b, "admin"), invalid),
            (Some(0), one, one, session, scoped, StatusCode::OK),
        ] {
            sqlx::query("UPDATE pos_orders SET location_id=?,branch_id=?,session_id=? WHERE business_id=? AND id=?")
                .bind(location).bind(branch).bind(register).bind(b).bind(sale).execute(&pool).await?;
            sqlx::query("UPDATE pos_sessions SET location_id=? WHERE business_id=? AND id=?")
                .bind(drawer)
                .bind(b)
                .bind(session)
                .execute(&pool)
                .await?;
            assert_eq!(
                send(user).await.status(),
                expected,
                "gift={} order={location:?} branch={branch:?} session={drawer:?}",
                code.is_some()
            );
            if expected != StatusCode::OK {
                assert_eq!(balance(&pool, b, &card).await?, "100.00");
                let unpaid:i64=sqlx::query_scalar("SELECT COUNT(*) FROM pos_orders o WHERE business_id=? AND id=? AND payment_status='unpaid'
                    AND NOT EXISTS (SELECT 1 FROM pos_outbox f WHERE f.business_id=o.business_id AND f.subject_id=o.id)
                    AND NOT EXISTS (SELECT 1 FROM pos_order_payments p WHERE p.order_id=o.id)")
                    .bind(b).bind(sale).fetch_one(&pool).await?;
                assert_eq!(unpaid, 1);
            }
        }
    }
    assert_eq!(balance(&pool, b, &card).await?, "90.00");
    assert_eq!(changes.0.load(Ordering::SeqCst), 2);
    cleanup(&pool, b + 1).await?;
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_replay_repairs_only_the_original_closed_session_sales() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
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
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let card = card(&pool, b, 20).await?;
    let send = |user| payment_response(&api, user, sale, Some(&card));
    let user = cashier(b, "admin");
    // A shared lock permits the debit but blocks the sales refresh after commit.
    let mut blocker = pool.begin().await?;
    sqlx::query("SELECT id FROM pos_sessions WHERE business_id=? AND id=? FOR SHARE")
        .bind(b)
        .bind(session)
        .fetch_one(&mut *blocker)
        .await?;
    for _ in 0..2 {
        assert_eq!(
            send(user.clone()).await.status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(balance(&pool, b, &card).await?, "10.00");
    }
    blocker.rollback().await?;
    sqlx::query(
        "UPDATE pos_sessions SET status='closed',closed_at=NOW() WHERE business_id=? AND id=?",
    )
    .bind(b)
    .bind(session)
    .execute(&pool)
    .await?;
    let totals = || {
        sqlx::query_as::<_,(String,String,i32)>("SELECT CAST(total_sales AS CHAR),CAST(total_cash_sales AS CHAR),total_orders FROM pos_sessions WHERE business_id=? AND id=?")
        .bind(b).bind(session).fetch_one(&pool)
    };
    assert_eq!(
        send(gift_cashier(b, Some(1), None)).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(totals().await?, ("0.00".into(), "0.00".into(), 0));
    assert_eq!(send(user.clone()).await.status(), StatusCode::OK);
    assert_eq!(totals().await?, ("20.00".into(), "10.00".into(), 1));
    sqlx::query("UPDATE pos_sessions SET location_id=1 WHERE business_id=? AND id=?")
        .bind(b)
        .bind(session)
        .execute(&pool)
        .await?;
    assert_eq!(send(user.clone()).await.status(), StatusCode::CONFLICT);
    let replacement = open_session(&pool, b).await?;
    sqlx::query("UPDATE pos_orders SET session_id=? WHERE business_id=? AND id=?")
        .bind(replacement)
        .bind(b)
        .bind(sale)
        .execute(&pool)
        .await?;
    assert_eq!(send(user).await.status(), StatusCode::CONFLICT);
    assert_eq!(balance(&pool, b, &card).await?, "10.00");
    assert_eq!(changes.0.load(Ordering::SeqCst), 1);
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_closed_drawer_refusal_requires_unambiguous_nonpayment() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let api = app(&pool, Arc::default());
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let code = card(&pool, b, 20).await?;
    let release = || async {
        let response = payment_response(&api, cashier(b, "owner"), sale, Some(&code)).await;
        let status = response.status();
        let body: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
        status == StatusCode::CONFLICT && body["message"] == "gift_payment_drawer_closed"
    };
    for (status, closed, location, definitive) in [
        (None, true, None, false),
        (Some("closed"), false, None, false),
        (Some("closed"), true, Some(1), false),
        (Some("closed"), true, None, true),
    ] {
        sqlx::query("UPDATE pos_sessions SET status=?,closed_at=IF(?,NOW(),NULL),location_id=? WHERE business_id=? AND id=?")
            .bind(status).bind(closed).bind(location).bind(b).bind(session).execute(&pool).await?;
        assert_eq!(release().await, definitive);
    }
    for field in [
        "payment_status=NULL",
        "payment_status='partial'",
        "payment_status='paid'",
        "payment_status='unpaid',paid_at=NOW()",
        "paid_at=NULL,amount_paid=NULL",
        "amount_paid=2",
        "amount_paid=0,cash_amount=1",
        "cash_amount=NULL,total=25",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE pos_orders SET {field} WHERE business_id=? AND id=?"
        )))
        .bind(b)
        .bind(sale)
        .execute(&pool)
        .await?;
        assert!(!release().await, "{field}");
    }
    sqlx::query("UPDATE pos_orders SET total=20 WHERE business_id=? AND id=?")
        .bind(b)
        .bind(sale)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO pos_audit_log (business_id,branch_id,employee_id,action,entity_type,entity_id,reason,note)
        VALUES (?,0,?,'gift_card.settled','order',?,'','')")
        .bind(b).bind(b).bind(sale).execute(&pool).await?;
    assert!(!release().await);
    sqlx::query(
        "DELETE FROM pos_audit_log WHERE business_id=? AND entity_type='order' AND entity_id=?",
    )
    .bind(b)
    .bind(sale)
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO pos_order_payments (order_id,method,amount) SELECT id,'card',1 FROM pos_orders WHERE business_id=? AND id=?")
        .bind(b).bind(sale).execute(&pool).await?;
    assert!(!release().await);
    sqlx::query("DELETE p FROM pos_order_payments p JOIN pos_orders o ON o.id=p.order_id WHERE o.business_id=? AND o.id=?")
        .bind(b).bind(sale).execute(&pool).await?;
    assert!(release().await);
    sqlx::query("INSERT INTO pos_gift_card_transactions (gift_card_id,owner_id,business_id,type,order_ref,amount,balance_after,created_by) SELECT id,owner_id,business_id,'redeem',?,1,19,? FROM pos_gift_cards WHERE business_id=? AND code=?")
        .bind(format!("order:{sale}")).bind(b).bind(b).bind(&code).execute(&pool).await?;
    assert!(!release().await);
    assert_eq!(balance(&pool, b, &code).await?, "20.00");
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn gift_replay_only_confirms_paid_orders_without_starting_payment() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let session = open_session(&pool, b).await?;
    for (link, initial, count) in [
        (None, None, 0),
        (Some(0), Some(false), 1),
        (Some(session), None, 2),
    ] {
        let sale = order(&pool, b, link, false).await?;
        let code = card(&pool, b, 25).await?;
        let key = sale.to_string();
        let send = |retry: Option<bool>, lines: Value| {
            let mut body = json!({"tenders":lines});
            if let Some(flag) = retry {
                body["replay_only"] = json!(flag);
            }
            send_gift(api.clone(), cashier(b, "owner"), sale, &key, body)
        };
        let lines = json!([gift(&code, 2000)]);
        let replay = || send(Some(true), lines.clone());
        let refusal = replay().await;
        assert_eq!(refusal.status(), StatusCode::CONFLICT);
        let body: Value =
            serde_json::from_slice(&to_bytes(refusal.into_body(), 4096).await.unwrap()).unwrap();
        assert_ne!(body["message"], "gift_payment_drawer_closed");
        assert_eq!(balance(&pool, b, &code).await?, "25.00");
        assert_eq!(changes.0.load(Ordering::SeqCst), count);
        assert_eq!(send(initial, lines.clone()).await.status(), StatusCode::OK);
        if link == Some(session) {
            sqlx::query("UPDATE pos_sessions SET status='closed',closed_at=NOW(),location_id=2 WHERE business_id=? AND id=?")
                .bind(b).bind(session).execute(&pool).await?;
            assert_eq!(replay().await.status(), StatusCode::CONFLICT);
            sqlx::query("UPDATE pos_sessions SET location_id=NULL WHERE business_id=? AND id=?")
                .bind(b)
                .bind(session)
                .execute(&pool)
                .await?;
            open_session(&pool, b).await?;
        }
        let denied = send_gift(
            api.clone(),
            gift_cashier(b, None, Some(1)),
            sale,
            &key,
            json!({"tenders":lines,"replay_only":true}),
        )
        .await;
        assert_eq!(denied.status(), StatusCode::FORBIDDEN);
        assert_eq!(replay().await.status(), StatusCode::OK);
        assert_eq!(
            send(Some(false), lines.clone()).await.status(),
            StatusCode::OK
        );
        assert_eq!(send(None, lines.clone()).await.status(), StatusCode::OK);
        assert_eq!(
            send(Some(true), json!([gift(&code, 1000), cash(1000)]))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(balance(&pool, b, &code).await?, "5.00");
        assert_eq!(changes.0.load(Ordering::SeqCst), count + 1);
    }
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn noncash_gift_tenders_require_the_original_drawer_even_on_recovery() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let session = open_session(&pool, b).await?;
    let sale = order(&pool, b, Some(session), false).await?;
    let code = card(&pool, b, 25).await?;
    let missing = order(&pool, b, Some(i64::MAX), false).await?;
    sqlx::query("UPDATE pos_sessions SET location_id=2 WHERE business_id=? AND id=?")
        .bind(b)
        .bind(session)
        .execute(&pool)
        .await?;
    for id in [sale, missing] {
        for replay in [false, true] {
            let body = json!({"replay_only":replay,"tenders":[gift(&code,2000)]});
            assert_eq!(
                send_gift(api.clone(), cashier(b, "admin"), id, "mismatch", body)
                    .await
                    .status(),
                StatusCode::BAD_REQUEST
            );
        }
    }
    sqlx::query("UPDATE pos_sessions SET location_id=NULL,status='closed',closed_at=NOW() WHERE business_id=? AND id=?")
        .bind(b).bind(session).execute(&pool).await?;
    open_session(&pool, b).await?;
    for lines in [
        json!([gift(&code, 2000)]),
        json!([gift(&code,500),{"method":"card","amount_cents":"1500"}]),
    ] {
        for replay in [false, true] {
            let response = send_gift(
                api.clone(),
                cashier(b, "admin"),
                sale,
                "old",
                json!({"replay_only":replay,"tenders":lines}),
            )
            .await;
            assert_eq!(response.status(), StatusCode::CONFLICT);
            let body: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap())
                    .unwrap();
            assert_eq!(body["message"], "gift_payment_drawer_closed");
        }
    }
    assert_eq!(balance(&pool, b, &code).await?, "25.00");
    assert_eq!(changes.0.load(Ordering::SeqCst), 0);
    cleanup(&pool, b).await
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn payments_without_a_drawer_still_require_the_order_location() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = i64::from(uuid::Uuid::new_v4().as_fields().0) + 1000000;
    sqlx::query("INSERT INTO businesses(id,owner_id,name) VALUES (?,?,UUID())")
        .bind(b)
        .bind(b)
        .execute(&pool)
        .await?;
    let customer = sqlx::query(
        "INSERT INTO crm_customers(owner_id,business_id,first_name) VALUES (?,?,'Test')",
    )
    .bind(b)
    .bind(b)
    .execute(&pool)
    .await?
    .last_insert_id();
    let session = open_session(&pool, b).await?;
    sqlx::query("UPDATE pos_sessions SET location_id=1 WHERE business_id=? AND id=?")
        .bind(b)
        .bind(session)
        .execute(&pool)
        .await?;
    let changes = Arc::new(Changes::default());
    let api = app(&pool, changes.clone());
    let drawer = || {
        sqlx::query_as::<_, (i64, String, String)>(
        "SELECT CAST(total_orders AS SIGNED), CAST(total_sales AS CHAR), CAST(total_cash_sales AS CHAR)
         FROM pos_sessions WHERE business_id=? AND id=?",
    ).bind(b).bind(session).fetch_one(&pool)
    };
    let mut recorded = 0;
    for (method, register, location, branch, role) in [
        ("on_account", Some(session), Some(1), Some(2), "cashier"),
        ("card", Some(session), Some(0), Some(1), "cashier"),
        ("cash", None, Some(1), None, "cashier"),
        ("card", None, Some(2), None, "owner"),
        ("on_account", None, None, None, "admin"),
    ] {
        let sale = order(&pool, b, register, false).await?;
        let before = drawer().await?;
        let send = |user: AuthUser| {
            api.clone().layer(Extension(user)).oneshot(
                Request::post(format!("/pos/orders/payments/v1/orders/{sale}/payment"))
                    .header("Idempotency-Key", uuid::Uuid::new_v4().to_string())
                    .body(Body::from(
                        json!({"payment_method":method,"amount_paid":20}).to_string(),
                    ))
                    .unwrap(),
            )
        };
        for (loc, fallback, user, expected) in [
            (
                Some(2),
                Some(1),
                cashier(b, "cashier"),
                StatusCode::FORBIDDEN,
            ),
            (None, None, cashier(b, "cashier"), StatusCode::FORBIDDEN),
            (
                Some(1),
                None,
                cashier(b, "unprivileged"),
                StatusCode::FORBIDDEN,
            ),
            (
                Some(1),
                None,
                cashier(b + 1, "owner"),
                StatusCode::NOT_FOUND,
            ),
            (location, branch, cashier(b, role), StatusCode::OK),
        ] {
            sqlx::query("UPDATE pos_orders SET location_id=?,branch_id=?,customer_id=? WHERE business_id=? AND id=?")
                .bind(loc).bind(fallback).bind(customer).bind(b).bind(sale).execute(&pool).await?;
            assert_eq!(
                send(user).await.unwrap().status(),
                expected,
                "{method} at {loc:?} with branch {fallback:?}"
            );
            if expected != StatusCode::OK {
                let untouched: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM pos_orders o WHERE o.business_id=? AND o.id=? AND o.status='pending'
                     AND o.payment_status='unpaid' AND o.paid_at IS NULL AND o.amount_paid=0 AND o.cash_amount IS NULL
                     AND NOT EXISTS (SELECT 1 FROM pos_outbox f WHERE f.business_id=o.business_id AND f.subject_id=o.id)
                     AND NOT EXISTS (SELECT 1 FROM finance_invoices i WHERE i.business_id=o.business_id AND i.source_type='pos_order' AND i.source_id=o.id)")
                    .bind(b).bind(sale).fetch_one(&pool).await?;
                assert_eq!(untouched, 1);
                assert_eq!(drawer().await?, before);
                assert_eq!(changes.0.load(Ordering::SeqCst), recorded);
            }
        }
        recorded += 1;
        if role != "cashier" {
            assert_eq!(
                send(cashier(b, "cashier")).await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        assert_eq!(
            send(cashier(b, role)).await.unwrap().status(),
            StatusCode::CONFLICT
        );
        assert_eq!(changes.0.load(Ordering::SeqCst), recorded);
        // Drain deferred stock delivery before removing the fixture.
        SqlOrders(pool.clone()).deliver(b, sale).await.unwrap();
    }
    let invoices: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM finance_invoices WHERE business_id=? AND customer_id=? AND source_type='pos_order'")
        .bind(b).bind(customer).fetch_one(&pool).await?;
    assert_eq!(invoices, 2);
    cleanup(&pool, b).await?;
    for statement in [
        "DELETE FROM finance_outbox WHERE business_id=?",
        "DELETE FROM finance_invoices WHERE business_id=?",
        "DELETE FROM finance_invoice_sequences WHERE business_id=?",
        "DELETE FROM stock_pos_sales WHERE business_id=?",
        "DELETE FROM crm_customers WHERE business_id=?",
        "DELETE FROM businesses WHERE id=?",
    ] {
        sqlx::query(statement).bind(b).execute(&pool).await?;
    }
    Ok(())
}
