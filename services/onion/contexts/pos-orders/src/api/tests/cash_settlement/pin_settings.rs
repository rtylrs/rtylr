//! With a PIN sign-in, the PIN user's Team role at the order's location decides
//! voids and refunds, and their own POS settings there decide order discounts,
//! on top of the account's role.
use super::refund_entry::{app_with, drawer, limited, open_at, place, refunds, Staff};
use super::*;
use serde_json::{json, Value};

const VOIDS: &str = "Your POS settings do not allow voids";
const REFUNDS: &str = "Your POS settings do not allow refunds";
const DISCOUNTS: &str = "You cannot apply discounts";
const LIMIT: &str = "Discount exceeds your allowed limit";
const ZERO: &str = "Your discount limit is 0";
const NOT_HERE: &str = "Your PIN is not set up at this location";

async fn call(
    app: &Router,
    user: AuthUser,
    path: String,
    token: Option<&str>,
    key: Option<&str>,
    body: Value,
) -> (StatusCode, String) {
    let mut request = Request::post(path);
    if let Some(token) = token {
        request = request.header("X-POS-Operator-Token", token);
    }
    if let Some(key) = key {
        request = request.header("Idempotency-Key", key);
    }
    let response = app
        .clone()
        .layer(Extension(user))
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let message = ["message", "error"]
        .iter()
        .find_map(|k| body.get(k).and_then(Value::as_str))
        .unwrap_or_default()
        .to_owned();
    (status, message)
}

/// One place on the roster: flags are void, refund, discount, then the limit.
async fn roster(
    pool: &MySqlPool,
    business: i64,
    user: i64,
    location: i64,
    flags: (bool, bool, bool, f64),
) -> sqlx::Result<i64> {
    let id = sqlx::query(
        "INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name,can_void,can_refund,can_apply_discount,max_discount_pct)
         VALUES(?,?,?,?,'Sam',?,?,?,?)",
    )
    .bind(business)
    .bind(business)
    .bind(user)
    .bind(location)
    .bind(flags.0)
    .bind(flags.1)
    .bind(flags.2)
    .bind(flags.3)
    .execute(pool)
    .await?
    .last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn set(pool: &MySqlPool, id: i64, assignment: &str) -> sqlx::Result<()> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE pos_users SET {assignment} WHERE id=?"
    )))
    .bind(id)
    .execute(pool)
    .await
    .map(|_| ())
}

async fn status(pool: &MySqlPool, business: i64, id: i64) -> sqlx::Result<(String, String)> {
    sqlx::query_as(
        "SELECT status,CAST(COALESCE(discount_amount,0) AS CHAR) FROM pos_orders WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_one(pool)
    .await
}

/// An unpaid order at the location with one line of 20.
async fn priced(pool: &MySqlPool, business: i64, session: i64, location: i64) -> sqlx::Result<i64> {
    let id = open_at(pool, business, session, location).await?;
    sqlx::query(
        "INSERT INTO pos_order_items(order_id,name,quantity,unit_price,tax_rate,total) VALUES(?,'Tea',1,20,0,20)",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(id)
}

fn void(id: i64) -> String {
    format!("/pos/orders/v1/orders/{id}/void")
}
fn refund(id: i64) -> String {
    format!("/pos/orders/refunds/v1/orders/{id}/refund")
}
fn discount(id: i64) -> String {
    format!("/pos/orders/discounts/v1/orders/{id}/discount")
}
fn reversal() -> Value {
    json!({"amount": 5.0, "reason": "returned"})
}
fn percent(value: f64) -> Value {
    json!({"discount_type": "percentage", "discount_value": value, "reason": "regular"})
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn pin_users_team_role_decides_reversals_and_their_settings_discounts() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 2000000;
    let employee = business + 7;
    let both: &[&str] = &["1", "2"];
    let app_of = |grants: &[(&str, &[&str])]| {
        let person = Staff(limited(business, grants));
        app_with(&pool, Gate::new("test", Arc::new(person)))
    };
    // Who signs in with the PIN: a cashier, a manager of location 2 and one of both.
    let app = app_of(&[("pos:orders:create", both)]);
    let two: &[&str] = &["2"];
    let other = app_of(&[("pos:orders:void", two), ("pos:orders:refund", two)]);
    let manager = app_of(&[("pos:orders:void", both), ("pos:orders:refund", both)]);
    let issuer = Gate::new("test", Arc::new(NoAccess));
    // The account may void, refund and discount at both locations.
    let account = || {
        limited(
            business,
            &[
                ("pos:orders:create", both),
                ("pos:orders:edit", both),
                ("pos:orders:void", both),
                ("pos:orders:void:approve", both),
                ("pos:orders:void:override", both),
                ("pos:orders:refund", both),
                ("pos:orders:refund:approve", both),
                ("pos:orders:refund:override", both),
                ("pos:orders:discount", both),
            ],
        )
    };
    let owner = || cashier(business, "owner");
    // The account's own place at 1 allows everything up to 50%.
    roster(&pool, business, business, 1, (true, true, true, 50.)).await?;
    // The PIN user gives no discount at 1, and up to 10% at 2. The void and
    // refund flags of a roster row are leftovers that decide nothing.
    let here = roster(&pool, business, employee, 1, (true, true, false, 0.)).await?;
    let there = roster(&pool, business, employee, 2, (true, true, true, 10.)).await?;
    let till = drawer(&pool, business, business, 1).await?;
    let token = |location: i64, place: i64| {
        issuer
            .issue(business, location, employee, place, business)
            .unwrap()
            .0
    };
    let pin = token(1, here);

    // No PIN token: the account decides, as before.
    let open = priced(&pool, business, till, 1).await?;
    let paid = place(&pool, business, Some(till), 1).await?;
    let (code, _) = call(&app, account(), discount(open), None, None, percent(40.)).await;
    assert_eq!(code, StatusCode::OK, "account discount");
    let (code, _) = call(
        &app,
        account(),
        refund(paid),
        None,
        Some("plain"),
        reversal(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "account refund");
    let (code, _) = call(&app, account(), void(open), None, None, reversal()).await;
    assert_eq!(code, StatusCode::OK, "account void");

    // Not in their role here: refused with the reason, and nothing changes.
    let refused = |what: &'static str| {
        move |(code, message): (StatusCode, String)| {
            assert_eq!(code, StatusCode::FORBIDDEN, "{what}");
            assert_eq!(message, what);
        }
    };
    for (app, user) in [(&app, account()), (&app, owner()), (&other, account())] {
        let open = priced(&pool, business, till, 1).await?;
        let paid = place(&pool, business, Some(till), 1).await?;
        refused(VOIDS)(call(app, user.clone(), void(open), Some(&pin), None, reversal()).await);
        refused(REFUNDS)(
            call(
                app,
                user.clone(),
                refund(paid),
                Some(&pin),
                Some(&format!("off-{paid}")),
                reversal(),
            )
            .await,
        );
        refused(DISCOUNTS)(call(app, user, discount(open), Some(&pin), None, percent(5.)).await);
        assert_eq!(
            status(&pool, business, open).await?,
            ("pending".into(), "0.00".into())
        );
        assert_eq!(refunds(&pool, business, paid).await?.0, 0);
    }

    // Approving or overriding is the account's call, as before: the PIN user's role does not apply.
    for action in ["approve", "override"] {
        let open = priced(&pool, business, till, 1).await?;
        let path = format!("/pos/orders/{open}/void/{action}");
        let (code, _) = call(&app, account(), path, Some(&pin), None, reversal()).await;
        assert_eq!(code, StatusCode::OK, "void {action}");
        assert_eq!(status(&pool, business, open).await?.0, "voided");
        let paid = place(&pool, business, Some(till), 1).await?;
        let path = format!("/pos/orders/{paid}/refund/{action}");
        let key = format!("{action}-{paid}");
        let (code, _) = call(&app, account(), path, Some(&pin), Some(&key), reversal()).await;
        assert_eq!(code, StatusCode::OK, "refund {action}");
        assert_eq!(refunds(&pool, business, paid).await?.0, 1);
    }

    // A token for the other location is no way around it.
    let open = priced(&pool, business, till, 1).await?;
    let (code, _) = call(
        &app,
        account(),
        void(open),
        Some(&token(2, there)),
        None,
        reversal(),
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN, "token for location 2");
    assert_eq!(status(&pool, business, open).await?.0, "pending");

    // Discounts on with a limit of 0: no discount at all, with its own reason.
    set(&pool, here, "can_apply_discount=TRUE").await?;
    let (code, message) = call(
        &app,
        account(),
        discount(open),
        Some(&pin),
        None,
        percent(5.),
    )
    .await;
    assert_eq!((code, message.as_str()), (StatusCode::FORBIDDEN, ZERO));
    let flat = json!({"discount_type": "fixed", "discount_value": 1.0, "reason": "regular"});
    let (code, message) = call(&app, account(), discount(open), Some(&pin), None, flat).await;
    assert_eq!((code, message.as_str()), (StatusCode::FORBIDDEN, ZERO));
    assert_eq!(status(&pool, business, open).await?.1, "0.00");

    // Allowed by their settings, up to the PIN user's own limit and not the account's.
    set(
        &pool,
        here,
        "can_void=FALSE,can_refund=FALSE,can_apply_discount=TRUE,max_discount_pct=10",
    )
    .await?;
    let (code, message) = call(
        &app,
        owner(),
        discount(open),
        Some(&pin),
        None,
        percent(40.),
    )
    .await;
    assert_eq!((code, message.as_str()), (StatusCode::BAD_REQUEST, LIMIT));
    let (code, _) = call(
        &app,
        account(),
        discount(open),
        Some(&pin),
        None,
        percent(10.),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "discount within the limit");
    assert_eq!(
        status(&pool, business, open).await?,
        ("pending".into(), "2.00".into())
    );
    // A second discount may not take the order past the limit.
    let (code, message) = call(
        &app,
        account(),
        discount(open),
        Some(&pin),
        None,
        percent(1.),
    )
    .await;
    assert_eq!((code, message.as_str()), (StatusCode::BAD_REQUEST, LIMIT));
    assert_eq!(status(&pool, business, open).await?.1, "2.00");
    // A manager's role allows both, whatever the roster row says.
    let (code, _) = call(
        &manager,
        account(),
        void(open),
        Some(&pin),
        None,
        reversal(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "void with the role");
    let paid = place(&pool, business, Some(till), 1).await?;
    let key = format!("on-{paid}");
    let (code, _) = call(
        &manager,
        account(),
        refund(paid),
        Some(&pin),
        Some(&key),
        reversal(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "refund with the role");

    // The role is taken away: a retry of what was done still answers, nothing new goes through.
    let (code, _) = call(
        &app,
        account(),
        refund(paid),
        Some(&pin),
        Some(&key),
        reversal(),
    )
    .await;
    assert_eq!(code, StatusCode::OK, "refund replay");
    assert_eq!(refunds(&pool, business, paid).await?, (1, "5.00".into()));
    let (code, _) = call(&app, account(), void(open), Some(&pin), None, reversal()).await;
    assert_eq!(code, StatusCode::OK, "void of a voided order");
    refused(REFUNDS)(
        call(
            &app,
            account(),
            refund(paid),
            Some(&pin),
            Some("again"),
            reversal(),
        )
        .await,
    );
    assert_eq!(refunds(&pool, business, paid).await?.0, 1);

    // No active place here any more: refused with its own reason.
    set(&pool, here, "is_active=FALSE").await?;
    let open = priced(&pool, business, till, 1).await?;
    let paid = place(&pool, business, Some(till), 1).await?;
    refused(NOT_HERE)(
        call(
            &manager,
            account(),
            void(open),
            Some(&pin),
            None,
            reversal(),
        )
        .await,
    );
    refused(NOT_HERE)(
        call(
            &manager,
            account(),
            refund(paid),
            Some(&pin),
            Some("gone"),
            reversal(),
        )
        .await,
    );
    refused(NOT_HERE)(
        call(
            &app,
            account(),
            discount(open),
            Some(&pin),
            None,
            percent(5.),
        )
        .await,
    );
    assert_eq!(status(&pool, business, open).await?.0, "pending");
    assert_eq!(refunds(&pool, business, paid).await?.0, 0);

    // One delete at a time: a transaction would hold locks other tests wait for.
    sqlx::query("DELETE i FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=?")
        .bind(business)
        .execute(&pool)
        .await?;
    for table in [
        "pos_refunds",
        "pos_audit_log",
        "pos_outbox",
        "pos_orders",
        "pos_sessions",
        "pos_users",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(business)
        .execute(&pool)
        .await?;
    }
    Ok(())
}
