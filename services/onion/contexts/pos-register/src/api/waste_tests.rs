use super::*;
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange},
    infrastructure::pos::record,
};
use onion_platform::{
    authorization::{EffectiveAccess, EffectiveAppAccess, Scope, APP_POS},
    tenant::TenantResolver,
};
use onion_pos_orders::application::{
    resume::{EmployeeAccess, Gate},
    Orders,
};
use serde_json::{json, Value};

pub(super) const A: i64 = 9731;
pub(super) const B: i64 = 9732;
pub(super) const TILL: i64 = 97311;
pub(super) const OTHER_TILL: i64 = 97312;
pub(super) const B_TILL: i64 = 97321;
pub(super) const FLOUR: i64 = 97341;
const B_FLOUR: i64 = 97342;
pub(super) const CAKE: i64 = 97343;
pub(super) const CASHIER: i64 = 97351;
pub(super) const LEFT: i64 = 97352;
pub(super) const NO_GRANT: i64 = 97354;
/// Active at the till, but the identity service cannot load them.
const UNLOADED: i64 = 97355;
pub(super) const DEVICE: i64 = 97390;
pub(super) const SECRET: &str = "waste-test-secret";
/// The tests share one database and reset the same two businesses.
pub(super) static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) struct Access;
#[async_trait::async_trait]
impl TenantResolver for Access {
    async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
        Ok(business)
    }
}
#[async_trait::async_trait]
impl EmployeeAccess for Access {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        match user {
            CASHIER => Some(member(business, user, &["pos:register:use"], TILL)),
            NO_GRANT => Some(member(business, user, &[], TILL)),
            _ => None,
        }
    }
}

pub(super) fn member(business: i64, user: i64, permissions: &[&str], location: i64) -> AuthUser {
    let mut app = EffectiveAppAccess {
        app_id: APP_POS.into(),
        licensed: true,
        has_access: true,
        ..Default::default()
    };
    let scope = Scope {
        scope_type: "pos_location".into(),
        id: location.to_string(),
    };
    for permission in permissions.iter().chain(["pos:orders:view"].iter()) {
        app.permissions.push((*permission).into());
        app.permission_scopes
            .insert((*permission).into(), vec![scope.clone()]);
    }
    AuthUser {
        business_id: business,
        user_id: user,
        effective_access: Some(EffectiveAccess {
            apps: vec![app],
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn owner(business: i64, admin: bool) -> AuthUser {
    let mut user = member(business, DEVICE, &[], TILL);
    let access = user.effective_access.as_mut().unwrap();
    access.is_owner = !admin;
    access.is_admin = admin;
    user
}

pub(super) fn service(pool: &sqlx::MySqlPool, secret: &str) -> Arc<Register> {
    let tenant = Arc::new(Access);
    Arc::new(Register {
        tenant,
        orders: Orders {
            repository: Arc::new(onion_pos_orders::infrastructure::SqlOrders(pool.clone())),
            backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
        },
        gate: Arc::new(Gate::new(secret, Arc::new(Access)).with_history(pool.clone())),
        catalog: crate::infrastructure::Catalog(pool.clone()),
    })
}

pub(super) async fn waste(
    s: &Arc<Register>,
    user: AuthUser,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method("POST");
    if let Some(token) = token {
        request = request.header("X-POS-Operator-Token", token);
    }
    let request = request
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = stock::waste(State(s.clone()), Extension(user), request)
        .await
        .unwrap_or_else(|error| error);
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 16)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn entry(location: i64, product: i64, quantity: f64, key: &str) -> Value {
    json!({
        "branch_id": location.to_string(), "product_id": product.to_string(),
        "quantity": quantity, "reason": "expired", "note": "expired",
        "client_key": key, "employee_id": "777"
    })
}

pub(super) async fn on_hand(pool: &sqlx::MySqlPool, b: i64, product: i64) -> sqlx::Result<f64> {
    sqlx::query_scalar("SELECT CAST(COALESCE(SUM(on_hand),0) AS DOUBLE) FROM stock_levels WHERE business_id=? AND product_id=?")
        .bind(b).bind(product).fetch_one(pool).await
}

pub(super) async fn fixtures() -> sqlx::Result<sqlx::MySqlPool> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    for table in [
        "pos_stock_uses",
        "pos_audit_log",
        "pos_outbox",
        "pos_orders",
        "stock_ledger",
        "stock_levels",
        "stock_locations",
        "inventory_cost_layers",
        "erp_recipe_lines",
        "erp_recipes",
        "erp_products",
        "pos_users",
        "pos_locations",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(A)
        .bind(B)
        .execute(&pool)
        .await?;
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES
            ({TILL},{A},{A},'Waste till'),({OTHER_TILL},{A},{A},'Waste back'),({B_TILL},{B},{B},'Other till');
         INSERT INTO erp_products(id,owner_id,business_id,name,cost_price,track_inventory) VALUES
            ({FLOUR},{A},{A},'Flour',2,1),({B_FLOUR},{B},{B},'Flour',2,1),({CAKE},{A},{A},'Cake',0,0);
         INSERT INTO erp_recipes(id,business_id,product_id,version,created_by) VALUES (97361,{A},{CAKE},1,1);
         INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position) VALUES ({A},97361,{FLOUR},0.5,0);
         INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name,is_active) VALUES
            (97371,{A},{A},{CASHIER},{TILL},'Cashier',1),(97372,{A},{A},{LEFT},{TILL},'Left',0),
            (97374,{A},{A},{NO_GRANT},{TILL},'No grant',1),
            (97375,{A},{A},{UNLOADED},{TILL},'Unloaded',1);"
    )))
    .execute(&pool)
    .await?;
    for (b, location, product) in [(A, TILL, FLOUR), (B, B_TILL, B_FLOUR)] {
        record(
            &pool,
            b,
            StockChange {
                action: StockAction::Receive,
                branch: location,
                product,
                quantity: 100.0,
                note: "opening".into(),
                employee: DEVICE,
            },
        )
        .await
        .unwrap();
    }
    Ok(pool)
}

/// A retried or double-tapped waste entry moves stock once and answers with the first result.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn waste_once_per_client_key_in_each_business() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let s = service(&pool, SECRET);
    let (status, first) = waste(
        &s,
        owner(A, false),
        None,
        entry(TILL, FLOUR, 2.0, "waste-key-0001"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, again) = waste(
        &s,
        owner(A, false),
        None,
        entry(TILL, FLOUR, 2.0, "waste-key-0001"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 98.0);
    assert_eq!(again["movement_id"], first["movement_id"]);
    // The wire leaves out a false flag.
    let duplicate = |body: &Value| body["duplicate"].as_bool().unwrap_or_default();
    assert_eq!((duplicate(&first), duplicate(&again)), (false, true));

    let (one, two) = tokio::join!(
        waste(
            &s,
            owner(A, false),
            None,
            entry(TILL, FLOUR, 1.0, "waste-key-0002")
        ),
        waste(
            &s,
            owner(A, false),
            None,
            entry(TILL, FLOUR, 1.0, "waste-key-0002")
        ),
    );
    assert_eq!((one.0, two.0), (StatusCode::OK, StatusCode::OK));
    assert_eq!(one.1["movement_id"], two.1["movement_id"]);
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 97.0);

    let (status, _) = waste(
        &s,
        owner(A, false),
        None,
        entry(TILL, FLOUR, 3.0, "waste-key-0001"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The same key in another business is that business's own entry.
    let (status, other) = waste(
        &s,
        owner(B, false),
        None,
        entry(B_TILL, B_FLOUR, 2.0, "waste-key-0001"),
    )
    .await;
    assert_eq!((status, duplicate(&other)), (StatusCode::OK, false));
    assert_eq!(on_hand(&pool, B, B_FLOUR).await?, 98.0);
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 97.0);

    // A recipe takes its ingredients once, each ledger row pointing at the one entry.
    for _ in 0..2 {
        let (status, body) = waste(
            &s,
            owner(A, false),
            None,
            entry(TILL, CAKE, 4.0, "waste-key-0003"),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 95.0);
    let rows: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT CAST(u.use_kind AS CHAR),CAST(COALESCE(u.reason,'') = 'expired' AS SIGNED),COUNT(l.id) FROM pos_stock_uses u
         JOIN stock_ledger l ON l.business_id=u.business_id AND l.reference_type='pos_stock_use' AND l.reference_id=u.id
         WHERE u.business_id=? GROUP BY u.id ORDER BY u.id",
    )
    .bind(A)
    .fetch_all(&pool)
    .await?;
    assert_eq!(rows, vec![("waste".into(), 1, 1); 3]);

    // Another business's product or location is not found, and records nothing.
    for (location, product) in [(TILL, B_FLOUR), (B_TILL, FLOUR)] {
        let (status, _) = waste(
            &s,
            owner(A, false),
            None,
            entry(location, product, 1.0, "waste-key-0004"),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let kept: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pos_stock_uses WHERE client_key='waste-key-0004'")
            .fetch_one(&pool)
            .await?;
    assert_eq!(kept, 0);
    assert_eq!(on_hand(&pool, B, B_FLOUR).await?, 98.0);
    Ok(())
}

/// A retry with more decimals than the column keeps is still the same entry.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn waste_retry_with_four_decimals_is_the_same_entry() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let s = service(&pool, SECRET);
    // 1.2345 is stored as 1.235; 0.5005 times 1000 is just under 500.5 as a float.
    for (quantity, key) in [(1.2345, "waste-key-0011"), (0.5005, "waste-key-0012")] {
        let (status, first) =
            waste(&s, owner(A, false), None, entry(TILL, FLOUR, quantity, key)).await;
        assert_eq!(status, StatusCode::OK, "{first}");
        let (status, again) =
            waste(&s, owner(A, false), None, entry(TILL, FLOUR, quantity, key)).await;
        assert_eq!(status, StatusCode::OK, "{quantity}: {again}");
        assert_eq!(again["movement_id"], first["movement_id"]);
        assert_eq!(again["duplicate"].as_bool(), Some(true));
    }
    let stored: Vec<f64> = sqlx::query_scalar(
        "SELECT CAST(quantity AS DOUBLE) FROM pos_stock_uses WHERE business_id=? ORDER BY id",
    )
    .bind(A)
    .fetch_all(&pool)
    .await?;
    assert_eq!(stored, vec![1.235, 0.501]);
    // A quantity that rounds to another thousandth is a different entry.
    let (status, _) = waste(
        &s,
        owner(A, false),
        None,
        entry(TILL, FLOUR, 1.2344, "waste-key-0011"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    Ok(())
}

/// The entry is recorded under the PIN employee, never the employee the body names.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn waste_is_recorded_under_the_pin_employee() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let s = service(&pool, SECRET);
    let issue = |b, user, puid| s.gate.issue(b, TILL, user, puid, DEVICE).unwrap().0;
    let actor = |key: &'static str| {
        let pool = pool.clone();
        async move {
            sqlx::query_as::<_, (i64, i64, i64, i64)>(
                "SELECT u.actor_id,CAST(u.actor_verified AS SIGNED),u.recorded_by,l.employee_id FROM pos_stock_uses u
                 JOIN stock_ledger l ON l.business_id=u.business_id AND l.reference_type='pos_stock_use' AND l.reference_id=u.id
                 WHERE u.business_id=? AND u.client_key=?",
            )
            .bind(A)
            .bind(key)
            .fetch_one(&pool)
            .await
        }
    };

    let token = issue(A, CASHIER, 97371);
    let (status, body) = waste(
        &s,
        owner(A, false),
        Some(&token),
        entry(TILL, FLOUR, 1.0, "pin-key-0001"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let ledger_employee: i64 = sqlx::query_scalar(
        "SELECT employee_id FROM stock_ledger WHERE business_id=? AND entry_type='waste'",
    )
    .bind(A)
    .fetch_one(&pool)
    .await?;
    assert_eq!(ledger_employee, CASHIER);
    assert_eq!(actor("pin-key-0001").await?, (CASHIER, 1, DEVICE, CASHIER));

    // Staff no longer active at the location: accepted and flagged for review.
    let left = issue(A, LEFT, 97372);
    let (status, body) = waste(
        &s,
        owner(A, false),
        Some(&left),
        entry(TILL, FLOUR, 1.0, "pin-key-0002"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(actor("pin-key-0002").await?, (LEFT, 0, DEVICE, LEFT));
    // ...but only when the device itself may record waste there.
    let device = member(A, DEVICE, &["pos:orders:view"], TILL);
    let (status, _) = waste(
        &s,
        device,
        Some(&left),
        entry(TILL, FLOUR, 1.0, "pin-key-0003"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // A token signed for another business, or with another key, is refused.
    let foreign = issue(B, CASHIER, 97371);
    let forged = service(&pool, "another-secret")
        .gate
        .issue(A, TILL, LEFT, 97372, DEVICE)
        .unwrap()
        .0;
    for token in [foreign, forged] {
        let (status, _) = waste(
            &s,
            owner(A, false),
            Some(&token),
            entry(TILL, FLOUR, 1.0, "pin-key-0004"),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    // The PIN employee's own grant decides.
    let token = issue(A, NO_GRANT, 97374);
    let (status, _) = waste(
        &s,
        owner(A, false),
        Some(&token),
        entry(TILL, FLOUR, 1.0, "pin-key-0005"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 98.0);
    Ok(())
}

/// Without a PIN sign-in the signed-in account records the waste and needs the grant itself.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn waste_needs_the_register_at_this_location() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let s = service(&pool, SECRET);
    let cases = [
        ("owner", owner(A, false), StatusCode::OK),
        ("admin", owner(A, true), StatusCode::OK),
        (
            "register user here",
            member(A, DEVICE, &["pos:register:use"], TILL),
            StatusCode::OK,
        ),
        (
            "stock manager",
            member(A, DEVICE, &["pos:employees:manage"], TILL),
            StatusCode::OK,
        ),
        (
            "register user elsewhere",
            member(A, DEVICE, &["pos:register:use"], OTHER_TILL),
            StatusCode::FORBIDDEN,
        ),
        (
            "member without the grant",
            member(A, DEVICE, &[], TILL),
            StatusCode::FORBIDDEN,
        ),
    ];
    for (index, (who, user, expected)) in cases.into_iter().enumerate() {
        let key = format!("role-key-000{index}");
        let (status, body) = waste(&s, user, None, entry(TILL, FLOUR, 1.0, &key)).await;
        assert_eq!(status, expected, "{who}: {body}");
    }
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 96.0);
    let recorded: Vec<i64> = sqlx::query_scalar(
        "SELECT employee_id FROM stock_ledger WHERE business_id=? AND entry_type='waste'",
    )
    .bind(A)
    .fetch_all(&pool)
    .await?;
    assert_eq!(recorded, vec![DEVICE; 4]);
    Ok(())
}

/// A PIN token signed with `SECRET` that expired an hour ago.
pub(super) fn expired(user: i64, roster: i64) -> String {
    use hmac::Mac;
    let now = chrono::Utc::now().timestamp();
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(b"rtylr/pos-operator/v1");
    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &json!({
            "iss": "rtylr-pos-operator", "aud": ["pos-operator"], "bid": A, "lid": TILL,
            "uid": user, "puid": roster, "did": DEVICE, "iat": now - 46_800, "exp": now - 3_600
        }),
        &jsonwebtoken::EncodingKey::from_secret(&mac.finalize().into_bytes()),
    )
    .unwrap()
}

/// Only staff who left the till are kept and flagged; every other refusal of the token stands.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn waste_refuses_tokens_the_gate_would_refuse() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    let pool = fixtures().await?;
    let s = service(&pool, SECRET);
    let send = |token: String, key: &'static str| {
        let s = s.clone();
        async move {
            waste(
                &s,
                owner(A, false),
                Some(&token),
                entry(TILL, FLOUR, 1.0, key),
            )
            .await
            .0
        }
    };
    assert_eq!(
        send(expired(LEFT, 97372), "gate-key-0001").await,
        StatusCode::UNAUTHORIZED
    );
    let elsewhere = s.gate.issue(A, OTHER_TILL, LEFT, 97372, DEVICE).unwrap().0;
    assert_eq!(
        send(elsewhere, "gate-key-0002").await,
        StatusCode::FORBIDDEN
    );
    // Active staff whose identity cannot be loaded are refused, as for orders.
    let unloaded = s.gate.issue(A, TILL, UNLOADED, 97375, DEVICE).unwrap().0;
    assert_eq!(send(unloaded, "gate-key-0003").await, StatusCode::FORBIDDEN);
    let left = s.gate.issue(A, TILL, LEFT, 97372, DEVICE).unwrap().0;
    sqlx::query("DELETE FROM pos_users WHERE business_id=? AND id=97372")
        .bind(A)
        .execute(&pool)
        .await?;
    assert_eq!(send(left, "gate-key-0004").await, StatusCode::FORBIDDEN);
    assert_eq!(on_hand(&pool, A, FLOUR).await?, 100.0);
    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_stock_uses WHERE business_id=?")
        .bind(A)
        .fetch_one(&pool)
        .await?;
    assert_eq!(kept, 0);
    Ok(())
}
