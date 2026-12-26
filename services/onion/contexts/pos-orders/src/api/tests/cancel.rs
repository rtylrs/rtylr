use super::*;
use crate::{application::resume::Gate, infrastructure::SqlOrders};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::time::Duration;

struct Tenant;
#[async_trait::async_trait]
impl TenantResolver for Tenant {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}
struct Quiet;
#[async_trait::async_trait]
impl OrderObserver for Quiet {
    async fn changed(&self, _: i64, _: i64) {}
    async fn menu_ticket(&self, _: i64, _: i64, _: &str) -> Option<String> {
        None
    }
}

/// "none" may see orders but not change them.
fn member(business: i64, role: &str) -> AuthUser {
    let permissions: Vec<String> = match role {
        "cashier" => vec!["pos:orders:create".into(), "pos:orders:view".into()],
        "none" => vec!["pos:orders:view".into()],
        _ => vec![],
    };
    let scope = Scope {
        scope_type: "pos_location".into(),
        id: "1".into(),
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
                    .map(|p| (p.clone(), vec![scope.clone()]))
                    .collect(),
                permissions,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

struct Shop {
    pool: MySqlPool,
    app: Router,
    business: i64,
}
impl Shop {
    async fn open() -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let app = router(
            Orders {
                repository: Arc::new(SqlOrders(pool.clone())),
                backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
            },
            Arc::new(Tenant),
            Arc::new(Quiet),
            Arc::new(Gate::new("test", Arc::new(NoAccess))),
        );
        Ok(Self {
            pool,
            app,
            business: i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000,
        })
    }
    async fn order(&self, status: &str, payment: Option<&str>) -> sqlx::Result<i64> {
        let id = sqlx::query(
            "INSERT INTO pos_orders(owner_id,business_id,location_id,order_number,status,total,payment_status)
            VALUES(?,?,1,UUID(),?,20,?)",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(status)
        .bind(payment)
        .execute(&self.pool)
        .await?
        .last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }
    async fn stored(&self, order: i64) -> sqlx::Result<(String, Option<String>)> {
        sqlx::query_as("SELECT status,payment_status FROM pos_orders WHERE id=?")
            .bind(order)
            .fetch_one(&self.pool)
            .await
    }
    async fn send(&self, user: AuthUser, method: &str, path: String, body: Value) -> StatusCode {
        self.app
            .clone()
            .layer(Extension(user))
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
    }
    async fn set(&self, user: AuthUser, order: i64, status: &str) -> StatusCode {
        let path = format!("/pos/orders/v1/orders/{order}/status");
        self.send(user, "PUT", path, json!({ "status": status }))
            .await
    }
    fn owner(&self) -> AuthUser {
        member(self.business, "owner")
    }
    /// Waits until this many requests queue for the row locked by `blocker`.
    async fn queued(&self, blocker: i64, expected: i64) {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT COUNT(DISTINCT w.REQUESTING_THREAD_ID)
                     FROM performance_schema.data_lock_waits w
                     JOIN performance_schema.data_locks l ON l.ENGINE_LOCK_ID=w.BLOCKING_ENGINE_LOCK_ID
                     JOIN performance_schema.threads t ON t.THREAD_ID=l.THREAD_ID
                     WHERE t.PROCESSLIST_ID=?",
                )
                .bind(blocker)
                .fetch_one(&self.pool)
                .await
                .unwrap();
                if waiting >= expected {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the requests must wait for the locked order");
    }
}

const LOCK: &str =
    "SELECT CAST(CONNECTION_ID() AS SIGNED) FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE";

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn only_an_order_without_a_payment_can_be_cancelled() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    for (status, payment, expected) in [
        ("pending", Some("unpaid"), StatusCode::OK),
        // Orders from before the column had a default.
        ("ready", None, StatusCode::OK),
        ("ready", Some("partial"), StatusCode::CONFLICT),
        ("paid", Some("paid"), StatusCode::CONFLICT),
        // Paid first, prepared afterwards: the status no longer shows the payment.
        ("ready", Some("paid"), StatusCode::CONFLICT),
        ("served", Some("paid"), StatusCode::CONFLICT),
        // A refund closed it already, and "cancelled" would hide the refund.
        ("refunded", Some("refunded"), StatusCode::CONFLICT),
        // Refunded, then moved on by mistake: cancelling is the only way out.
        ("ready", Some("refunded"), StatusCode::OK),
        ("voided", Some("unpaid"), StatusCode::OK),
    ] {
        let order = shop.order(status, payment).await?;
        let case = format!("{status} {payment:?}");
        assert_eq!(
            shop.set(shop.owner(), order, "cancelled").await,
            expected,
            "{case}"
        );
        let left = if expected == StatusCode::OK {
            "cancelled"
        } else {
            status
        };
        assert_eq!(
            shop.stored(order).await?,
            (left.into(), payment.map(Into::into)),
            "{case}"
        );
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn cancelling_again_succeeds_and_an_unknown_order_is_not_found() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    for payment in ["unpaid", "paid"] {
        let order = shop.order("cancelled", Some(payment)).await?;
        assert_eq!(
            shop.set(shop.owner(), order, "cancelled").await,
            StatusCode::OK
        );
    }
    let order = shop.order("pending", Some("paid")).await?;
    let stranger = member(shop.business + 1, "owner");
    for (user, id) in [(stranger, order), (shop.owner(), i64::MAX)] {
        assert_eq!(shop.set(user, id, "cancelled").await, StatusCode::NOT_FOUND);
    }
    assert_eq!(shop.stored(order).await?.0, "pending");
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_rule_holds_for_every_role_and_leaves_other_changes_alone() -> sqlx::Result<()> {
    let shop = Shop::open().await?;
    for role in ["owner", "admin", "cashier"] {
        let user = member(shop.business, role);
        let paid = shop.order("ready", Some("paid")).await?;
        let open = shop.order("ready", Some("unpaid")).await?;
        assert_eq!(
            shop.set(user.clone(), paid, "cancelled").await,
            StatusCode::CONFLICT,
            "{role}"
        );
        assert_eq!(
            shop.set(user, open, "cancelled").await,
            StatusCode::OK,
            "{role}"
        );
    }
    let paid = shop.order("paid", Some("paid")).await?;
    let none = member(shop.business, "none");
    assert_eq!(
        shop.set(none, paid, "cancelled").await,
        StatusCode::FORBIDDEN
    );
    for status in [
        "pending",
        "confirmed",
        "preparing",
        "ready",
        "served",
        "held",
        "held",
    ] {
        assert_eq!(
            shop.set(shop.owner(), paid, status).await,
            StatusCode::OK,
            "{status}"
        );
        assert_eq!(shop.stored(paid).await?.0, status);
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL and performance_schema lock visibility"]
async fn a_cancel_that_waited_for_a_payment_is_refused() -> sqlx::Result<()> {
    let shop = Arc::new(Shop::open().await?);
    let order = shop.order("ready", Some("unpaid")).await?;
    let mut payment = shop.pool.begin().await?;
    let blocker: i64 = sqlx::query_scalar(LOCK)
        .bind(shop.business)
        .bind(order)
        .fetch_one(&mut *payment)
        .await?;
    let cancel = tokio::spawn({
        let shop = shop.clone();
        async move { shop.set(shop.owner(), order, "cancelled").await }
    });
    shop.queued(blocker, 1).await;
    sqlx::query("UPDATE pos_orders SET status='paid',payment_status='paid' WHERE id=?")
        .bind(order)
        .execute(&mut *payment)
        .await?;
    payment.commit().await?;
    assert_eq!(cancel.await.unwrap(), StatusCode::CONFLICT);
    assert_eq!(
        shop.stored(order).await?,
        ("paid".into(), Some("paid".into()))
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL and performance_schema lock visibility"]
async fn a_payment_racing_a_cancel_leaves_only_one_of_them() -> sqlx::Result<()> {
    let shop = Arc::new(Shop::open().await?);
    for cancel_first in [false, true, false, true] {
        let order = shop.order("ready", Some("unpaid")).await?;
        let mut hold = shop.pool.begin().await?;
        let blocker: i64 = sqlx::query_scalar(LOCK)
            .bind(shop.business)
            .bind(order)
            .fetch_one(&mut *hold)
            .await?;
        let pay = {
            let shop = shop.clone();
            async move {
                let path = format!("/pos/orders/payments/v1/orders/{order}/payment");
                let body = json!({"payment_method": "card", "amount_paid": 20});
                shop.send(shop.owner(), "POST", path, body).await
            }
        };
        let cancel = {
            let shop = shop.clone();
            async move { shop.set(shop.owner(), order, "cancelled").await }
        };
        let (pay, cancel) = if cancel_first {
            let cancel = tokio::spawn(cancel);
            shop.queued(blocker, 1).await;
            (tokio::spawn(pay), cancel)
        } else {
            let pay = tokio::spawn(pay);
            shop.queued(blocker, 1).await;
            (pay, tokio::spawn(cancel))
        };
        shop.queued(blocker, 2).await;
        hold.commit().await?;
        let (paid, cancelled) = (pay.await.unwrap(), cancel.await.unwrap());
        let (status, payment) = shop.stored(order).await?;
        let payment = payment.unwrap();
        if paid == StatusCode::OK {
            assert_eq!(cancelled, StatusCode::CONFLICT);
            assert_eq!((status.as_str(), payment.as_str()), ("paid", "paid"));
        } else {
            assert_eq!(cancelled, StatusCode::OK, "payment answered {paid}");
            assert_eq!((status.as_str(), payment.as_str()), ("cancelled", "unpaid"));
        }
    }
    Ok(())
}
