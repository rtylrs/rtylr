use super::{safe_tests::actor, safe_tests::register, *};
use onion_erp_stock_transfers::infrastructure::adjustment::Arrival;
use onion_platform::authorization::Scope;
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

const RULE: &str = "Register goods entry tests";

/// Held by each test that seeds goods: their clean ups and seeds delete and
/// insert near each other's rows, and InnoDB's gap locks can deadlock them.
pub(super) static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Each test has its own businesses, so tests can run at once: two with the Register on, and
/// a third with it off.
pub(super) fn businesses(base: i64) -> [i64; 3] {
    [base + 1, base + 2, base + 3]
}

/// The till's location, its session, and another location of the business.
pub(super) fn till(business: i64) -> (i64, i64, i64) {
    (business + 10, business + 30, business + 20)
}

pub(super) fn cashier(business: i64, location: i64) -> AuthUser {
    let mut user = actor(business, false, false, None);
    let app = &mut user.effective_access.as_mut().unwrap().apps[0];
    app.permissions.push("pos:register:use".into());
    app.permission_scopes.insert(
        "pos:register:use".into(),
        vec![Scope {
            scope_type: "pos_location".into(),
            id: location.to_string(),
        }],
    );
    user
}

pub(super) async fn cleanup(pool: &MySqlPool, base: i64) -> sqlx::Result<()> {
    let [north, south, dark] = businesses(base);
    let rule = format!("{RULE} {base}");
    // By order id, so the delete locks only these orders' lines and not the other test's.
    let orders: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM erp_purchase_orders WHERE business_id IN (?,?,?)")
            .bind(north)
            .bind(south)
            .bind(dark)
            .fetch_all(pool)
            .await?;
    for id in orders {
        sqlx::query("DELETE FROM erp_purchase_order_items WHERE purchase_order_id=?")
            .bind(id)
            .execute(pool)
            .await?;
    }
    for table in [
        "pos_audit_log",
        "pos_outbox",
        "erp_outbox",
        "pos_register_entry_items",
        "pos_register_entry_links",
        "pos_cash_movements",
        "finance_expenses",
        "inventory_cost_layers",
        "stock_ledger",
        "stock_levels",
        "stock_locations",
        "erp_purchase_orders",
        "erp_products",
        "erp_suppliers",
        "pos_sessions",
        "pos_locations",
        "businesses",
    ] {
        let column = if table == "businesses" {
            "id"
        } else {
            "business_id"
        };
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE {column} IN (?,?,?)"
        )))
        .bind(north)
        .bind(south)
        .bind(dark)
        .execute(pool)
        .await?;
    }
    // By id: a delete by feature key locks a range of that shared index, and two tests cleaning
    // up at once deadlocked on it. Each rule goes with its conditions in one transaction: a rule
    // seen without its condition would turn the Register on for every business.
    let rules: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM feature_rules WHERE feature_key='app.pos.register' AND description=?",
    )
    .bind(&rule)
    .fetch_all(pool)
    .await?;
    for id in rules {
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM feature_rule_conditions WHERE rule_id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM feature_rules WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(())
}

pub(super) async fn seed(pool: &MySqlPool, base: i64) -> sqlx::Result<()> {
    cleanup(pool, base).await?;
    let [north, south, _] = businesses(base);
    for business in businesses(base) {
        let (location, session, other) = till(business);
        sqlx::query("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES (?,?,?,'USD','UTC')")
            .bind(business)
            .bind(format!("Goods test {business}"))
            .bind(business)
            .execute(pool)
            .await?;
        for (id, name) in [(location, "Cafe"), (other, "Kiosk")] {
            sqlx::query("INSERT INTO pos_locations (id,business_id,owner_id,name,currency) VALUES (?,?,?,?,'USD')")
                .bind(id)
                .bind(business)
                .bind(business)
                .bind(name)
                .execute(pool)
                .await?;
        }
        sqlx::query("INSERT INTO pos_sessions (id,business_id,owner_id,staff_id,location_id,status) VALUES (?,?,?,7,?,'open')")
            .bind(session)
            .bind(business)
            .bind(business)
            .bind(location)
            .execute(pool)
            .await?;
    }
    // A rule seen without its condition would turn the Register on for every business.
    let mut tx = pool.begin().await?;
    let rule = sqlx::query(
        "INSERT INTO feature_rules (feature_key,priority,description,variant,rollout_percentage,enabled)
         VALUES ('app.pos.register',1,?,'true',100,TRUE)",
    )
    .bind(format!("{RULE} {base}"))
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    sqlx::query("INSERT INTO feature_rule_conditions (rule_id,attribute,operator,value) VALUES (?,'business_id','in',?)")
        .bind(rule)
        .bind(format!("{north},{south}"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

pub(super) async fn insert(pool: &MySqlPool, sql: &str, binds: &[Value]) -> sqlx::Result<i64> {
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for value in binds {
        query = match value {
            Value::Number(n) => query.bind(n.as_i64()),
            Value::Null => query.bind(None::<i64>),
            other => query.bind(other.as_str().unwrap().to_owned()),
        };
    }
    Ok(i64::try_from(query.execute(pool).await?.last_insert_id()).unwrap())
}

pub(super) async fn supplier(pool: &MySqlPool, business: i64, name: &str) -> sqlx::Result<i64> {
    insert(
        pool,
        "INSERT INTO erp_suppliers (owner_id,business_id,name,is_active) VALUES (?,?,?,TRUE)",
        &[json!(business), json!(business), json!(name)],
    )
    .await
}

/// A product without a recipe; a supply is one the shop does not sell.
pub(super) async fn product(
    pool: &MySqlPool,
    business: i64,
    name: &str,
    supply: bool,
) -> sqlx::Result<i64> {
    insert(
        pool,
        "INSERT INTO erp_products (owner_id,business_id,name,cost_price,is_active,track_inventory,is_supply)
         VALUES (?,?,?,'1.50',TRUE,TRUE,?)",
        &[json!(business), json!(business), json!(name), json!(supply as i64)],
    )
    .await
}

/// A purchase order with lines of (product, ordered, unit cost); returns it and its line ids.
pub(super) async fn order(
    pool: &MySqlPool,
    business: i64,
    supplier: i64,
    status: &str,
    destination: Option<i64>,
    lines: &[(i64, &str, &str)],
) -> sqlx::Result<(i64, Vec<i64>)> {
    let id = insert(
        pool,
        "INSERT INTO erp_purchase_orders (owner_id,business_id,supplier_id,po_number,status,destination_location_id)
         VALUES (?,?,?,'PO-T',?,?)",
        &[json!(business), json!(business), json!(supplier), json!(status), json!(destination)],
    )
    .await?;
    let mut ids = Vec::new();
    for (product, ordered, cost) in lines {
        ids.push(
            insert(
                pool,
                "INSERT INTO erp_purchase_order_items (purchase_order_id,product_id,quantity_ordered,quantity_received,unit_cost,total_cost)
                 VALUES (?,?,?,0,?,0)",
                &[json!(id), json!(product), json!(ordered), json!(cost)],
            )
            .await?,
        );
    }
    Ok((id, ids))
}

pub(super) async fn enter(
    service: &Arc<Register>,
    user: AuthUser,
    business: i64,
    key: &str,
    fields: Value,
) -> Result<Value, StatusCode> {
    let (location, session, _) = till(business);
    let mut data = json!({
        "client_entry_id": key, "type": "expense", "amount": 20, "currency": "USD",
        "branch_id": location.to_string(), "session_id": session.to_string(),
        "description": "Delivery",
    });
    for (field, value) in fields.as_object().unwrap() {
        data[field] = value.clone();
    }
    let request = Request::new(axum::body::Body::from(data.to_string()));
    let response = create(State(service.clone()), Extension(user), request)
        .await
        .map_err(|error| error.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

pub(super) fn item(product: i64, quantity: &str) -> Value {
    json!({"product_id": product.to_string(), "quantity": quantity})
}

pub(super) fn ordered(product: i64, quantity: &str, line: i64) -> Value {
    json!({"product_id": product.to_string(), "quantity": quantity, "purchase_order_item_id": line.to_string()})
}

/// Stock of a product at a POS location, as stored.
pub(super) async fn stock(pool: &MySqlPool, business: i64, location: i64, product: i64) -> String {
    sqlx::query_scalar::<_, String>(
        "SELECT COALESCE((SELECT CAST(l.on_hand AS CHAR) FROM stock_levels l
           JOIN stock_locations s ON s.id=l.location_id AND s.business_id=l.business_id
           WHERE l.business_id=? AND s.source_table='pos_locations' AND s.source_id=? AND l.product_id=?),'none')",
    )
    .bind(business)
    .bind(location)
    .bind(product)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn count(pool: &MySqlPool, sql: &str, business: i64) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(business)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn received(pool: &MySqlPool, line: i64) -> String {
    sqlx::query_scalar(
        "SELECT CAST(quantity_received AS CHAR) FROM erp_purchase_order_items WHERE id=?",
    )
    .bind(line)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn status(pool: &MySqlPool, po: i64) -> String {
    sqlx::query_scalar("SELECT CAST(status AS CHAR) FROM erp_purchase_orders WHERE id=?")
        .bind(po)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn flags(pool: &MySqlPool, business: i64, key: &str) -> Option<String> {
    sqlx::query_scalar(
        "SELECT a.reason FROM pos_audit_log a JOIN pos_cash_movements m ON m.business_id=a.business_id AND m.id=a.entity_id
         WHERE a.business_id=? AND m.client_entry_id=? AND a.action='register.entry.goods_flagged'",
    )
    .bind(business)
    .bind(key)
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn register_goods_raise_stock_at_the_till_once() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    const BASE: i64 = 99_342_000;
    let [biz_n, biz_s, biz_d] = businesses(BASE);
    let pool = MySqlPoolOptions::new()
        .max_connections(6)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    seed(&pool, BASE).await?;
    let service = register(pool.clone());
    let (north, _, _) = till(biz_n);
    let (south, _, _) = till(biz_s);
    let milk = product(&pool, biz_n, "Milk", false).await?;
    let cups = product(&pool, biz_n, "Paper cups", true).await?;
    let south_beans = product(&pool, biz_s, "Beans", false).await?;
    let owner = || actor(biz_n, true, false, None);
    let lines = |product: i64| json!({"items": [item(product, "2.125"), item(product, "0.375")]});

    // A member without "Use the Register" is refused and nothing moves.
    assert_eq!(
        enter(
            &service,
            actor(biz_n, false, false, None),
            biz_n,
            "denied-01",
            lines(milk)
        )
        .await,
        Err(StatusCode::FORBIDDEN)
    );
    assert_eq!(stock(&pool, biz_n, north, milk).await, "none");

    // Owner, admin and a cashier with the permission each add 2.5 exactly at the till.
    for (key, user, total) in [
        ("owner-0001", owner(), "2.500"),
        ("admin-0001", actor(biz_n, false, true, None), "5.000"),
        ("cashier-01", cashier(biz_n, north), "7.500"),
    ] {
        let response = enter(&service, user, biz_n, key, lines(milk))
            .await
            .unwrap();
        assert_ne!(response["duplicate"], true, "{key}");
        assert_eq!(response["entry"]["items"][1]["quantity"], "0.375", "{key}");
        assert_eq!(stock(&pool, biz_n, north, milk).await, total, "{key}");
    }
    let stored: (String, String) = sqlx::query_as(
        "SELECT CAST(SUM(quantity) AS CHAR),CAST(COUNT(*) AS CHAR) FROM pos_register_entry_items WHERE business_id=?",
    )
    .bind(biz_n)
    .fetch_one(&pool)
    .await?;
    assert_eq!(stored, ("7.500".into(), "6".into()));

    // A retry, and the same entry sent twice at once, add nothing more.
    let again = enter(&service, owner(), biz_n, "owner-0001", lines(milk))
        .await
        .unwrap();
    assert_eq!(again["duplicate"], true);
    assert_eq!(again["entry"]["items"][0]["quantity"], "2.125");
    let mut open = Vec::new();
    for _ in 0..6 {
        open.push(pool.acquire().await?);
    }
    drop(open);
    let small = || json!({"items": [item(milk, "0.1"), item(milk, "0.2")]});
    let (first, second) = tokio::join!(
        enter(&service, owner(), biz_n, "racing-001", small()),
        enter(&service, owner(), biz_n, "racing-001", small()),
    );
    // A new entry leaves duplicate out.
    let mut duplicates = [
        first.unwrap()["duplicate"].as_bool().unwrap_or(false),
        second.unwrap()["duplicate"].as_bool().unwrap_or(false),
    ];
    duplicates.sort();
    assert_eq!(duplicates, [false, true]);
    assert_eq!(stock(&pool, biz_n, north, milk).await, "7.800");
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM stock_ledger WHERE business_id=? AND reference_type='pos_register_entry'", biz_n).await,
        4
    );

    // A supply without a recipe is received like any product, under the PIN employee.
    enter(
        &service,
        owner(),
        biz_n,
        "supply-001",
        json!({"items": [item(cups, "40")]}),
    )
    .await
    .unwrap();
    assert_eq!(stock(&pool, biz_n, north, cups).await, "40.000");

    // Another business's product is refused and nothing is written.
    for (key, user, business, foreign) in [
        ("foreign-01", owner(), biz_n, south_beans),
        ("foreign-02", cashier(biz_s, south), biz_s, milk),
    ] {
        assert_eq!(
            enter(
                &service,
                user,
                business,
                key,
                json!({"items": [item(foreign, "1")]})
            )
            .await,
            Err(StatusCode::NOT_FOUND),
            "{key}"
        );
    }
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id LIKE 'foreign-%'", biz_n).await
            + count(&pool, "SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id LIKE 'foreign-%'", biz_s).await,
        0
    );
    assert_eq!(stock(&pool, biz_s, south, south_beans).await, "none");

    // The other business records its own goods at its own till only.
    enter(
        &service,
        cashier(biz_s, south),
        biz_s,
        "south-0001",
        json!({"items": [item(south_beans, "3")]}),
    )
    .await
    .unwrap();
    assert_eq!(stock(&pool, biz_s, south, south_beans).await, "3.000");
    assert_eq!(stock(&pool, biz_n, north, milk).await, "7.800");

    // Malformed lines and goods on other types are refused.
    for (key, fields) in [
        ("bad-00001", json!({"items": [item(milk, "0")]})),
        ("bad-00002", json!({"items": [item(milk, "1.2345")]})),
        ("bad-00003", json!({"items": [item(milk, "-1")]})),
        (
            "bad-00004",
            json!({"items": [{"product_id": milk.to_string(), "quantity": "1", "unit_cost": "abc"}]}),
        ),
        (
            "bad-00005",
            json!({"type": "cash_out", "items": [item(milk, "1")]}),
        ),
        ("bad-00006", json!({"items": [ordered(milk, "1", 5)]})),
        ("bad-00007", json!({"purchase_order_id": "5"})),
        // Without a client key, stock could be added once per send.
        (
            "bad-00008",
            json!({"client_entry_id": null, "items": [item(milk, "1")]}),
        ),
        // A product's lines together may not pass a million units.
        (
            "bad-00009",
            json!({"items": [item(milk, "600000"), item(milk, "400000.001")]}),
        ),
    ] {
        assert_eq!(
            enter(&service, owner(), biz_n, key, fields).await,
            Err(StatusCode::BAD_REQUEST),
            "{key}"
        );
    }

    // A product whose stock total would pass what it can hold keeps its line without stock and
    // is flagged, never refused: the entry may have been queued offline. Other lines still count.
    let bulk = product(&pool, biz_n, "Bulk", false).await?;
    sqlx::query("UPDATE erp_products SET stock_quantity='9500000' WHERE id=?")
        .bind(bulk)
        .execute(&pool)
        .await?;
    let full = enter(
        &service,
        owner(),
        biz_n,
        "overflow-1",
        json!({"items": [item(bulk, "600000"), item(milk, "1")]}),
    )
    .await
    .unwrap();
    assert_eq!(full["entry"]["items"].as_array().map(Vec::len), Some(2));
    assert_eq!(stock(&pool, biz_n, north, bulk).await, "none");
    assert_eq!(stock(&pool, biz_n, north, milk).await, "8.800");
    assert_eq!(
        flags(&pool, biz_n, "overflow-1").await.as_deref(),
        Some("stock_overflow")
    );
    let total: String =
        sqlx::query_scalar("SELECT CAST(stock_quantity AS CHAR) FROM erp_products WHERE id=?")
            .bind(bulk)
            .fetch_one(&pool)
            .await?;
    assert_eq!(total, "9500000.000");

    // A product deleted since the entry was made is kept as a line without stock, and flagged.
    let gone = product(&pool, biz_n, "Gone", false).await?;
    sqlx::query("DELETE FROM erp_products WHERE id=?")
        .bind(gone)
        .execute(&pool)
        .await?;
    let kept = enter(
        &service,
        owner(),
        biz_n,
        "deleted-01",
        json!({"items": [item(gone, "2")]}),
    )
    .await
    .unwrap();
    assert_eq!(kept["entry"]["items"][0]["product_id"], gone.to_string());
    let rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_register_entry_items i JOIN pos_cash_movements m
           ON m.business_id=i.business_id AND m.id=i.entry_id
         WHERE i.business_id=? AND m.client_entry_id='deleted-01' AND i.product_id=? AND i.quantity=2",
    )
    .bind(biz_n)
    .bind(gone)
    .fetch_one(&pool)
    .await?;
    assert_eq!(rows, 1);
    assert_eq!(stock(&pool, biz_n, north, gone).await, "none");
    assert_eq!(
        flags(&pool, biz_n, "deleted-01").await.as_deref(),
        Some("product_missing")
    );

    // A cost of zero typed at the till is kept and flagged for a look.
    enter(
        &service,
        owner(),
        biz_n,
        "zero-cost1",
        json!({"items": [{"product_id": milk.to_string(), "quantity": "1", "unit_cost": "0"}]}),
    )
    .await
    .unwrap();
    assert_eq!(stock(&pool, biz_n, north, milk).await, "9.800");
    assert_eq!(
        flags(&pool, biz_n, "zero-cost1").await.as_deref(),
        Some("unit_cost_zero")
    );

    // With the Register off, goods are refused like any expense.
    let dark_milk = product(&pool, biz_d, "Milk", false).await?;
    assert_eq!(
        enter(
            &service,
            actor(biz_d, true, false, None),
            biz_d,
            "dark-00001",
            json!({"items": [item(dark_milk, "1")]})
        )
        .await,
        Err(StatusCode::CONFLICT)
    );
    assert_eq!(stock(&pool, biz_d, till(biz_d).0, dark_milk).await, "none");

    cleanup(&pool, BASE).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn register_goods_confirm_a_purchase_order_partly_then_fully() -> sqlx::Result<()> {
    let _serial = SERIAL.lock().await;
    const BASE: i64 = 99_343_000;
    let [biz_n, biz_s, _] = businesses(BASE);
    let pool = MySqlPoolOptions::new()
        .max_connections(6)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    seed(&pool, BASE).await?;
    let service = register(pool.clone());
    let (north, _, kiosk) = till(biz_n);
    let grain = supplier(&pool, biz_n, "Grain Mill").await?;
    let other = supplier(&pool, biz_n, "Other Mill").await?;
    let south_mill = supplier(&pool, biz_s, "Grain Mill").await?;
    let flour = product(&pool, biz_n, "Flour", true).await?;
    let sugar = product(&pool, biz_n, "Sugar", false).await?;
    let south_flour = product(&pool, biz_s, "Flour", false).await?;
    let (po, lines) = order(
        &pool,
        biz_n,
        grain,
        "sent",
        None,
        &[(flour, "5", "2.00"), (sugar, "2.5", "3.00")],
    )
    .await?;
    let pick = |items: Value| json!({"supplier_id": grain.to_string(), "supplier_name": "Grain Mill", "purchase_order_id": po.to_string(), "items": items});
    let owner = || actor(biz_n, true, false, None);

    // Part of the order arrives: the order is partly received and stock rises at the till.
    let first = enter(
        &service,
        cashier(biz_n, north),
        biz_n,
        "po-part-01",
        pick(json!([ordered(flour, "3", lines[0])])),
    )
    .await
    .unwrap();
    assert_eq!(first["entry"]["purchase_order_id"], po.to_string());
    assert_eq!(
        first["entry"]["items"][0]["purchase_order_item_id"],
        lines[0].to_string()
    );
    assert_eq!(
        (received(&pool, lines[0]).await, status(&pool, po).await),
        ("3.000".into(), "partial".into())
    );
    assert_eq!(stock(&pool, biz_n, north, flour).await, "3.000");
    // The order line's cost is the stock's cost.
    let cost: String = sqlx::query_scalar(
        "SELECT CAST(unit_cost AS CHAR) FROM inventory_cost_layers WHERE business_id=? AND product_id=? AND reference_type='pos_register_entry'",
    )
    .bind(biz_n)
    .bind(flour)
    .fetch_one(&pool)
    .await?;
    assert_eq!(cost, "2.000000");

    // A retry counts nothing twice.
    let retry = enter(
        &service,
        cashier(biz_n, north),
        biz_n,
        "po-part-01",
        pick(json!([ordered(flour, "3", lines[0])])),
    )
    .await
    .unwrap();
    assert_eq!(retry["duplicate"], true);
    assert_eq!(retry["entry"]["purchase_order_id"], po.to_string());
    assert_eq!(received(&pool, lines[0]).await, "3.000");
    assert_eq!(stock(&pool, biz_n, north, flour).await, "3.000");

    // The rest arrives with an extra 0.25 of sugar: the order is received in full, the extra
    // still adds stock, and History flags it.
    enter(
        &service,
        owner(),
        biz_n,
        "po-rest-01",
        pick(json!([
            ordered(flour, "2", lines[0]),
            ordered(sugar, "2.75", lines[1])
        ])),
    )
    .await
    .unwrap();
    assert_eq!(received(&pool, lines[0]).await, "5.000");
    assert_eq!(received(&pool, lines[1]).await, "2.500");
    assert_eq!(status(&pool, po).await, "received");
    assert_eq!(stock(&pool, biz_n, north, flour).await, "5.000");
    assert_eq!(stock(&pool, biz_n, north, sugar).await, "2.750");
    assert_eq!(
        flags(&pool, biz_n, "po-rest-01").await.as_deref(),
        Some("purchase_order_exceeded")
    );
    assert_eq!(flags(&pool, biz_n, "po-part-01").await, None);

    // An entry queued before the order closed is still recorded: its goods are plain lines.
    let late = enter(
        &service,
        owner(),
        biz_n,
        "po-late-01",
        pick(json!([ordered(flour, "1", lines[0])])),
    )
    .await
    .unwrap();
    assert_eq!(
        late["entry"]["items"][0]["purchase_order_item_id"],
        Value::Null
    );
    assert_eq!(received(&pool, lines[0]).await, "5.000");
    assert_eq!(stock(&pool, biz_n, north, flour).await, "6.000");
    assert_eq!(
        flags(&pool, biz_n, "po-late-01").await.as_deref(),
        Some("purchase_order_closed")
    );

    // Another supplier's order is not counted, and is flagged.
    let (theirs, their_lines) = order(
        &pool,
        biz_n,
        other,
        "approved",
        None,
        &[(flour, "1", "2.00")],
    )
    .await?;
    let response = enter(
        &service,
        owner(),
        biz_n,
        "po-other-1",
        json!({"supplier_id": grain.to_string(), "purchase_order_id": theirs.to_string(), "items": [ordered(flour, "1", their_lines[0])]}),
    )
    .await
    .unwrap();
    assert_eq!(
        response["entry"]["items"][0]["purchase_order_item_id"],
        Value::Null
    );
    assert_eq!(received(&pool, their_lines[0]).await, "0.000");
    assert_eq!(
        flags(&pool, biz_n, "po-other-1").await.as_deref(),
        Some("purchase_order_supplier")
    );

    // Refused with nothing written: another business's order, a line of another order, a line
    // whose product differs, a missing order.
    let (elsewhere, elsewhere_lines) = order(
        &pool,
        biz_n,
        grain,
        "sent",
        Some(kiosk),
        &[(flour, "1", "2.00")],
    )
    .await?;
    let (foreign, foreign_lines) = order(
        &pool,
        biz_s,
        south_mill,
        "sent",
        None,
        &[(south_flour, "1", "2.00")],
    )
    .await?;
    let (open_po, open_lines) = order(
        &pool,
        biz_n,
        grain,
        "sent",
        Some(north),
        &[(flour, "4", "2.00")],
    )
    .await?;
    let before = stock(&pool, biz_n, north, flour).await;
    for (key, po, items) in [
        (
            "refuse-002",
            foreign,
            json!([ordered(south_flour, "1", foreign_lines[0])]),
        ),
        ("refuse-003", foreign, json!([item(flour, "1")])),
        (
            "refuse-004",
            open_po,
            json!([ordered(flour, "1", elsewhere_lines[0])]),
        ),
        (
            "refuse-005",
            open_po,
            json!([ordered(sugar, "1", open_lines[0])]),
        ),
        ("refuse-006", 987_654_321, json!([item(flour, "1")])),
    ] {
        let fields = json!({"supplier_id": grain.to_string(), "purchase_order_id": po.to_string(), "items": items});
        assert_eq!(
            enter(&service, owner(), biz_n, key, fields).await,
            Err(StatusCode::NOT_FOUND),
            "{key}"
        );
    }
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id LIKE 'refuse-%'", biz_n).await,
        0
    );
    assert_eq!(stock(&pool, biz_n, north, flour).await, before);
    for line in [elsewhere_lines[0], foreign_lines[0], open_lines[0]] {
        assert_eq!(received(&pool, line).await, "0.000");
    }
    assert_eq!(
        stock(&pool, biz_s, till(biz_s).0, south_flour).await,
        "none"
    );

    // An order going to another location is not counted: its goods arrived here, so they are
    // plain lines that add stock at this till, and History flags it.
    let away = enter(
        &service,
        owner(),
        biz_n,
        "po-away-01",
        json!({"supplier_id": grain.to_string(), "purchase_order_id": elsewhere.to_string(), "items": [ordered(flour, "1", elsewhere_lines[0])]}),
    )
    .await
    .unwrap();
    assert_eq!(away["entry"]["purchase_order_id"], elsewhere.to_string());
    assert_eq!(
        away["entry"]["items"][0]["purchase_order_item_id"],
        Value::Null
    );
    assert_eq!(received(&pool, elsewhere_lines[0]).await, "0.000");
    assert_eq!(status(&pool, elsewhere).await, "sent");
    assert_eq!(
        stock(&pool, biz_n, north, flour).await,
        format!("{:.3}", before.parse::<f64>().unwrap() + 1.0)
    );
    assert_eq!(
        flags(&pool, biz_n, "po-away-01").await.as_deref(),
        Some("purchase_order_location")
    );

    // An order for this location, sent twice at once, is counted once.
    let fields = || json!({"supplier_id": grain.to_string(), "purchase_order_id": open_po.to_string(), "items": [ordered(flour, "1.5", open_lines[0])]});
    let (a, b) = tokio::join!(
        enter(&service, owner(), biz_n, "po-race-01", fields()),
        enter(&service, owner(), biz_n, "po-race-01", fields()),
    );
    assert!(a.is_ok() && b.is_ok());
    assert_eq!(received(&pool, open_lines[0]).await, "1.500");
    assert_eq!(status(&pool, open_po).await, "partial");

    cleanup(&pool, BASE).await?;
    Ok(())
}

/// The entry's products are first read without a lock, so one can be deleted before the stock
/// write locks them. The locked read must not find it, so the entry flags it instead of adding
/// stock to a product that is gone.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_product_deleted_after_the_first_read_is_not_found_under_the_lock() -> sqlx::Result<()> {
    const BASE: i64 = 99_344_000;
    let [biz_n, _, _] = businesses(BASE);
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    seed(&pool, BASE).await?;
    let milk = product(&pool, biz_n, "Milk", false).await?;
    let gone = product(&pool, biz_n, "Gone", false).await?;

    let mut tx = pool.begin().await?;
    let seen: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM erp_products WHERE business_id=? AND id IN (?,?)")
            .bind(biz_n)
            .bind(milk)
            .bind(gone)
            .fetch_one(&mut *tx)
            .await?;
    assert_eq!(seen, 2);
    sqlx::query("DELETE FROM erp_products WHERE id=?")
        .bind(gone)
        .execute(&pool)
        .await?;
    let arrivals = [milk, gone].map(|product| Arrival {
        product,
        quantity: 1.0,
        cost: None,
    });
    let locked = super::super::goods::overflowing(&mut tx, biz_n, &arrivals).await?;
    assert_eq!(locked.found, std::collections::BTreeSet::from([milk]));
    assert!(locked.full.is_empty());
    tx.rollback().await?;

    cleanup(&pool, BASE).await?;
    Ok(())
}
