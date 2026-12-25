use super::*;
use crate::{
    application::resume::{EmployeeAccess, Gate},
    infrastructure::SqlOrders,
};
use onion_platform::authorization::{EffectiveAccess, EffectiveAppAccess, Scope};
use serde_json::{json, Value};
use sqlx::MySqlPool;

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
struct Staff;
#[async_trait::async_trait]
impl EmployeeAccess for Staff {
    async fn load_employee(&self, business: i64, user: i64) -> Option<AuthUser> {
        let mut employee = member(business, "cashier", &["1"]);
        employee.user_id = user;
        Some(employee)
    }
}

/// "none" is a member of the POS without the permission to change orders.
fn member(business: i64, role: &str, locations: &[&str]) -> AuthUser {
    let permissions: Vec<String> = match role {
        "cashier" => vec!["pos:orders:create".into(), "pos:orders:view".into()],
        "none" => vec!["pos:orders:view".into()],
        _ => vec![],
    };
    let scopes: Vec<_> = locations
        .iter()
        .map(|id| Scope {
            scope_type: "pos_location".into(),
            id: (*id).into(),
        })
        .collect();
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
                    .map(|p| (p.clone(), scopes.clone()))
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
    async fn open(business: i64) -> sqlx::Result<Self> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        sqlx::query(
            "INSERT INTO businesses(id,name,owner_id,currency) VALUES(?,CONCAT('Driver ',?),?,'USD')",
        )
        .bind(business)
        .bind(business)
        .bind(business)
        .execute(&pool)
        .await?;
        let app = router(
            Orders {
                repository: Arc::new(SqlOrders(pool.clone())),
                backplane: Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
            },
            Arc::new(Tenant),
            Arc::new(Quiet),
            Arc::new(Gate::new("test", Arc::new(Staff))),
        );
        Ok(Self {
            pool,
            app,
            business,
        })
    }
    /// A staff member at a location, returning their roster row.
    async fn staff(&self, user: i64, location: i64, name: &str, active: bool) -> sqlx::Result<i64> {
        let id = sqlx::query(
            "INSERT INTO pos_users(owner_id,business_id,user_id,location_id,name,is_active) VALUES(?,?,?,?,?,?)",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(user)
        .bind(location)
        .bind(name)
        .bind(active)
        .execute(&self.pool)
        .await?
        .last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }
    async fn order(
        &self,
        location: Option<i64>,
        kind: &str,
        status: &str,
        payment: &str,
    ) -> sqlx::Result<i64> {
        let id = sqlx::query(
            "INSERT INTO pos_orders(owner_id,business_id,location_id,order_number,type,status,total,payment_status)
            VALUES(?,?,?,UUID(),?,?,20,?)",
        )
        .bind(self.business)
        .bind(self.business)
        .bind(location)
        .bind(kind)
        .bind(status)
        .bind(payment)
        .execute(&self.pool)
        .await?
        .last_insert_id();
        Ok(i64::try_from(id).unwrap())
    }
    async fn delivery(&self) -> sqlx::Result<i64> {
        self.order(Some(1), "delivery", "pending", "unpaid").await
    }
    async fn send(
        &self,
        user: AuthUser,
        method: &str,
        path: String,
        token: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("X-POS-Operator-Token", token);
        }
        let response = self
            .app
            .clone()
            .layer(Extension(user))
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    async fn set(&self, user: AuthUser, order: i64, driver: i64) -> (StatusCode, Value) {
        let path = format!("/pos/orders/v1/orders/{order}/driver");
        let body = json!({"driver_user_id": driver.to_string()});
        self.send(user, "PUT", path, None, body).await
    }
    async fn stored(&self, order: i64) -> sqlx::Result<Option<i64>> {
        sqlx::query_scalar(
            "SELECT driver_user_id FROM pos_order_drivers WHERE business_id=? AND order_id=?",
        )
        .bind(self.business)
        .bind(order)
        .fetch_optional(&self.pool)
        .await
    }
    /// The order's History as (action, employee, before, after).
    async fn history(&self, order: i64) -> sqlx::Result<Vec<(String, i64, Value, Value)>> {
        let rows = sqlx::query_as::<_, (String, i64, String, String)>(
            "SELECT action,employee_id,CAST(before_state AS CHAR),CAST(after_state AS CHAR) FROM pos_audit_log
            WHERE business_id=? AND entity_type='order' AND entity_id=? ORDER BY id",
        )
        .bind(self.business)
        .bind(order)
        .fetch_all(&self.pool)
        .await?;
        let parse = |s: String| serde_json::from_str(&s).unwrap();
        Ok(rows
            .into_iter()
            .map(|(action, who, old, new)| (action, who, parse(old), parse(new)))
            .collect())
    }
    async fn close(self) -> sqlx::Result<()> {
        for table in [
            "pos_order_drivers",
            "pos_audit_log",
            "pos_orders",
            "pos_users",
            "pos_order_sequences",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id=?"
            )))
            .bind(self.business)
            .execute(&self.pool)
            .await?;
        }
        sqlx::query("DELETE FROM businesses WHERE id=?")
            .bind(self.business)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

fn fresh() -> i64 {
    i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1_000_000
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn driver_is_set_changed_and_cleared_with_a_history_line_each() -> sqlx::Result<()> {
    let shop = Shop::open(fresh()).await?;
    let (rami, sara) = (shop.business + 1, shop.business + 2);
    shop.staff(rami, 1, "Rami", true).await?;
    shop.staff(sara, 1, "Sara", true).await?;
    let owner = || member(shop.business, "owner", &[]);
    let order = shop.delivery().await?;

    let (status, body) = shop.set(owner(), order, rami).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        (&body["driver_user_id"], &body["driver_name"]),
        (&json!(rami.to_string()), &json!("Rami"))
    );
    // The list and the detail both name the driver; an order without one says nothing.
    let bare = shop.delivery().await?;
    let (_, list) = shop
        .send(
            owner(),
            "GET",
            "/pos/orders/v1/orders".into(),
            None,
            json!({}),
        )
        .await;
    let listed = |id: i64| {
        list["orders"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == json!(id.to_string()))
            .unwrap()
            .clone()
    };
    assert_eq!(listed(order)["driver_name"], "Rami");
    assert!(listed(bare).get("driver_name").is_none_or(Value::is_null));
    let path = format!("/pos/orders/v1/orders/{order}");
    let (_, detail) = shop.send(owner(), "GET", path, None, json!({})).await;
    assert_eq!(detail["order"]["driver_user_id"], json!(rami.to_string()));

    // The same driver again changes nothing, even once they have left.
    sqlx::query("UPDATE pos_users SET is_active=FALSE WHERE business_id=? AND user_id=?")
        .bind(shop.business)
        .bind(rami)
        .execute(&shop.pool)
        .await?;
    assert_eq!(shop.set(owner(), order, rami).await.0, StatusCode::OK);
    assert_eq!(shop.history(order).await?.len(), 1);

    assert_eq!(shop.set(owner(), order, sara).await.0, StatusCode::OK);
    let (status, body) = shop.set(owner(), order, 0).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body.get("driver_user_id").is_none_or(Value::is_null),
        "{body}"
    );
    assert_eq!(shop.set(owner(), order, 0).await.0, StatusCode::OK);
    assert_eq!(shop.stored(order).await?, None);

    let lines = shop.history(order).await?;
    let told: Vec<_> = lines
        .iter()
        .map(|(action, _, old, new)| {
            (
                action.as_str(),
                old["driver_name"].as_str(),
                new["driver_name"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        told,
        [
            ("order.driver_assigned", None, Some("Rami")),
            ("order.driver_changed", Some("Rami"), Some("Sara")),
            ("order.driver_cleared", Some("Sara"), None),
        ]
    );
    // An omitted driver is a mistake, not a request to clear it.
    for body in [json!({}), json!({"driver_user_id": "-1"})] {
        let path = format!("/pos/orders/v1/orders/{order}/driver");
        let (status, _) = shop.send(owner(), "PUT", path, None, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn driver_follows_the_callers_permission_and_location() -> sqlx::Result<()> {
    let shop = Shop::open(fresh()).await?;
    let business = shop.business;
    let (rami, cashier) = (business + 1, business + 2);
    shop.staff(rami, 1, "Rami", true).await?;
    let roster = shop.staff(cashier, 1, "Lea", true).await?;
    let cases = [
        ("owner", member(business, "owner", &[]), StatusCode::OK),
        ("admin", member(business, "admin", &[]), StatusCode::OK),
        (
            "cashier here",
            member(business, "cashier", &["1"]),
            StatusCode::OK,
        ),
        (
            "cashier elsewhere",
            member(business, "cashier", &["2"]),
            StatusCode::FORBIDDEN,
        ),
        (
            "without the permission",
            member(business, "none", &["1"]),
            StatusCode::FORBIDDEN,
        ),
    ];
    for (who, user, expected) in cases {
        let order = shop.delivery().await?;
        assert_eq!(shop.set(user, order, rami).await.0, expected, "{who}");
        let saved = (expected == StatusCode::OK).then_some(rami);
        assert_eq!(shop.stored(order).await?, saved, "{who}");
    }

    // The PIN employee, not the till's account, is who the History names.
    let gate = Gate::new("test", Arc::new(Staff));
    let order = shop.delivery().await?;
    let path = format!("/pos/orders/v1/orders/{order}/driver");
    let body = json!({"driver_user_id": rami.to_string()});
    let (token, _) = gate.issue(business, 1, cashier, roster, business).unwrap();
    let till = || member(business, "cashier", &["1", "2"]);
    let (status, _) = shop
        .send(till(), "PUT", path.clone(), Some(&token), body.clone())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shop.history(order).await?[0].1, cashier);
    // A PIN sign-in at one location does not reach another's order.
    let there = shop.order(Some(2), "delivery", "pending", "unpaid").await?;
    let (status, _) = shop
        .send(
            till(),
            "PUT",
            format!("/pos/orders/v1/orders/{there}/driver"),
            Some(&token),
            body.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(shop.stored(there).await?, None);
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn driver_is_active_staff_of_the_orders_business_and_location() -> sqlx::Result<()> {
    let shop = Shop::open(fresh()).await?;
    let other = Shop::open(fresh()).await?;
    let base = shop.business;
    let (here, gone, elsewhere, foreign) = (base + 1, base + 2, base + 3, base + 4);
    shop.staff(here, 1, "Rami", true).await?;
    shop.staff(gone, 1, "Gone", false).await?;
    shop.staff(elsewhere, 2, "Elsewhere", true).await?;
    other.staff(foreign, 1, "Foreign", true).await?;
    let owner = || member(shop.business, "owner", &[]);
    let order = shop.delivery().await?;
    for driver in [gone, elsewhere, foreign, base + 9] {
        assert_eq!(
            shop.set(owner(), order, driver).await.0,
            StatusCode::NOT_FOUND,
            "{}",
            driver - base
        );
    }
    // Another business's order is unknown here and stays untouched.
    let theirs = other.delivery().await?;
    assert_eq!(
        shop.set(owner(), theirs, here).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(other.stored(theirs).await?, None);
    assert!(other.history(theirs).await?.is_empty());

    for (location, kind, status, payment) in [
        (Some(1), "delivery", "paid", "paid"),
        (Some(1), "delivery", "pending", "partial"),
        (Some(1), "delivery", "cancelled", "unpaid"),
        (Some(1), "delivery", "voided", "unpaid"),
        (Some(1), "delivery", "refunded", "refunded"),
        (Some(1), "takeaway", "pending", "unpaid"),
        (None, "delivery", "pending", "unpaid"),
    ] {
        let id = shop.order(location, kind, status, payment).await?;
        let (code, body) = shop.set(owner(), id, here).await;
        assert_eq!(code, StatusCode::CONFLICT, "{kind} {status} {payment}");
        assert!(body["message"].as_str().is_some_and(|m| !m.is_empty()));
        assert_eq!(shop.stored(id).await?, None);
        assert!(shop.history(id).await?.is_empty());
    }
    assert_eq!(shop.stored(order).await?, None);
    other.close().await?;
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn concurrent_driver_changes_keep_one_driver_and_a_true_history() -> sqlx::Result<()> {
    let shop = Shop::open(fresh()).await?;
    let drivers: Vec<i64> = (1..=4).map(|n| shop.business + n).collect();
    for driver in &drivers {
        shop.staff(*driver, 1, &format!("Driver {driver}"), true)
            .await?;
    }
    let order = shop.delivery().await?;
    let owner = || member(shop.business, "owner", &[]);
    let (a, b, c, d) = tokio::join!(
        shop.set(owner(), order, drivers[0]),
        shop.set(owner(), order, drivers[1]),
        shop.set(owner(), order, drivers[2]),
        shop.set(owner(), order, drivers[3]),
    );
    for (status, body) in [a, b, c, d] {
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    // Each line starts from the driver the one before it left, whatever order they land in.
    let mut lines = shop.history(order).await?;
    assert_eq!(lines.len(), 4);
    let mut now = Value::Null;
    while !lines.is_empty() {
        let next = lines
            .iter()
            .position(|(_, _, old, _)| old["driver_user_id"] == now)
            .expect("the lines form one chain");
        now = lines.remove(next).3["driver_user_id"].clone();
    }
    assert_eq!(shop.stored(order).await?, now.as_i64());
    shop.close().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn driver_follows_a_split_and_leaves_an_order_that_stops_being_a_delivery() -> sqlx::Result<()>
{
    let shop = Shop::open(fresh()).await?;
    let rami = shop.business + 1;
    shop.staff(rami, 1, "Rami", true).await?;
    let owner = || member(shop.business, "owner", &[]);
    let product = sqlx::query(
        "INSERT INTO erp_products(owner_id,business_id,name,sale_price,tax_rate,is_active,is_supply) VALUES(?,?,'Tea',10,0,TRUE,FALSE)",
    )
    .bind(shop.business)
    .bind(shop.business)
    .execute(&shop.pool)
    .await?
    .last_insert_id();
    let mut items = Vec::new();
    let order = shop.delivery().await?;
    for _ in 0..2 {
        let id = sqlx::query(
            "INSERT INTO pos_order_items(order_id,menu_item_id,name,quantity,unit_price,total) VALUES(?,?,'Tea',1,10,10)",
        )
        .bind(order)
        .bind(product)
        .execute(&shop.pool)
        .await?
        .last_insert_id();
        items.push(id.to_string());
    }
    assert_eq!(shop.set(owner(), order, rami).await.0, StatusCode::OK);
    let (status, body) = shop
        .send(
            owner(),
            "POST",
            format!("/pos/orders/splits/v1/orders/{order}/split"),
            None,
            json!({"splits":[{"item_ids":[items[0]]},{"item_ids":[items[1]]}]}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let children: Vec<i64> = body["order_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(children.len(), 2);
    for child in &children {
        assert_eq!(shop.stored(*child).await?, Some(rami));
    }

    for (kind, kept) in [("delivery", Some(rami)), ("takeaway", None)] {
        let (status, body) = shop
            .send(
                owner(),
                "PUT",
                format!("/pos/orders/{}/resume", children[0]),
                None,
                json!({"type": kind, "location_id": 0, "items":[{"menu_item_id": product, "quantity": 1}]}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(shop.stored(children[0]).await?, kept, "{kind}");
    }
    let lines = shop.history(children[0]).await?;
    let (action, _, old, _) = lines.last().unwrap();
    assert_eq!(
        (action.as_str(), old["driver_name"].as_str()),
        ("order.driver_cleared", Some("Rami"))
    );

    sqlx::query("DELETE i FROM pos_order_items i JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=?")
        .bind(shop.business)
        .execute(&shop.pool)
        .await?;
    sqlx::query("DELETE FROM erp_products WHERE business_id=?")
        .bind(shop.business)
        .execute(&shop.pool)
        .await?;
    shop.close().await
}
