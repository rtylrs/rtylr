use super::{safe_tests::actor, safe_tests::register, *};
use onion_platform::authorization::Scope;
use serde_json::{json, Value};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

const NORTH: i64 = 99_341_001;
const SOUTH: i64 = 99_341_002;
const RULE: &str = "Register supplier entry tests";

fn till(business: i64) -> (i64, i64) {
    (business + 10, business + 30)
}

fn cashier(business: i64, location: i64) -> AuthUser {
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

async fn cleanup(pool: &MySqlPool) -> sqlx::Result<()> {
    for table in [
        "pos_audit_log",
        "pos_outbox",
        "pos_cash_movements",
        "finance_expenses",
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
            "DELETE FROM {table} WHERE {column} IN (?,?)"
        )))
        .bind(NORTH)
        .bind(SOUTH)
        .execute(pool)
        .await?;
    }
    // By id: a delete by feature key locks a range of that shared index, and two tests cleaning
    // up at once deadlocked on it. Each rule goes with its conditions in one transaction: a rule
    // seen without its condition would turn the Register on for every business.
    let rules: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM feature_rules WHERE feature_key='app.pos.register' AND description=?",
    )
    .bind(RULE)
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

async fn seed(pool: &MySqlPool) -> sqlx::Result<()> {
    cleanup(pool).await?;
    for business in [NORTH, SOUTH] {
        let (location, session) = till(business);
        sqlx::query("INSERT INTO businesses (id,name,owner_id,currency,timezone) VALUES (?,?,?,'USD','UTC')")
            .bind(business)
            .bind(format!("Supplier test {business}"))
            .bind(business)
            .execute(pool)
            .await?;
        sqlx::query("INSERT INTO pos_locations (id,business_id,owner_id,name,currency) VALUES (?,?,?,'Cafe','USD')")
            .bind(location)
            .bind(business)
            .bind(business)
            .execute(pool)
            .await?;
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
    .bind(RULE)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    sqlx::query("INSERT INTO feature_rule_conditions (rule_id,attribute,operator,value) VALUES (?,'business_id','in',?)")
        .bind(rule)
        .bind(format!("{NORTH},{SOUTH}"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}

async fn supplier(pool: &MySqlPool, business: i64, name: &str) -> sqlx::Result<i64> {
    let id = sqlx::query(
        "INSERT INTO erp_suppliers (owner_id,business_id,name,is_active) VALUES (?,?,?,TRUE)",
    )
    .bind(business)
    .bind(business)
    .bind(name)
    .execute(pool)
    .await?
    .last_insert_id();
    Ok(i64::try_from(id).unwrap())
}

async fn enter(
    service: &Arc<Register>,
    user: AuthUser,
    business: i64,
    key: &str,
    supplier: Value,
) -> Result<Value, StatusCode> {
    let (location, session) = till(business);
    let mut data = json!({
        "client_entry_id": key, "type": "expense", "amount": 12.5, "currency": "USD",
        "branch_id": location.to_string(), "session_id": session.to_string(),
        "description": "Delivery",
    });
    for (field, value) in supplier.as_object().unwrap() {
        data[field] = value.clone();
    }
    let request = Request::new(axum::body::Body::from(data.to_string()));
    let response = create(State(service.clone()), Extension(user), request)
        .await
        .map_err(|error| error.status())?;
    let bytes = axum::body::to_bytes(response.into_body(), 65536)
        .await
        .unwrap();
    Ok(serde_json::from_slice(&bytes).unwrap())
}

/// Supplier id of the entry and of its Finance expense, by client entry id.
async fn stored(
    pool: &MySqlPool,
    business: i64,
    key: &str,
) -> sqlx::Result<(Option<i64>, Option<i64>, Value)> {
    let (entry, id, payload): (Option<i64>, i64, Value) = sqlx::query_as(
        "SELECT m.supplier_id,m.id,o.payload FROM pos_cash_movements m
         JOIN pos_outbox o ON o.business_id=m.business_id AND o.subject_type='pos_register_entry' AND o.subject_id=m.id
         WHERE m.business_id=? AND m.client_entry_id=?",
    )
    .bind(business)
    .bind(key)
    .fetch_one(pool)
    .await?;
    let expense: Option<i64> = sqlx::query_scalar(
        "SELECT supplier_id FROM finance_expenses
         WHERE business_id=? AND source_type='pos_register_entry' AND source_id=?",
    )
    .bind(business)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok((entry, expense, payload))
}

async fn named(pool: &MySqlPool, business: i64, name: &str) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT id FROM erp_suppliers WHERE business_id=? AND name=? ORDER BY id")
        .bind(business)
        .bind(name)
        .fetch_all(pool)
        .await
}

fn entry_supplier(response: &Value) -> Option<i64> {
    response["entry"]["supplier_id"]
        .as_str()
        .map(|id| id.parse().unwrap())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn register_entry_keeps_its_supplier_and_creates_a_typed_one_once() -> sqlx::Result<()> {
    // The goods and delivery tests write the same tables at once; InnoDB gap
    // locks between them can deadlock, so they take turns.
    let _serial = super::goods_tests::SERIAL.lock().await;
    let pool = MySqlPoolOptions::new()
        .max_connections(6)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    seed(&pool).await?;
    let service = register(pool.clone());
    let (north_location, _) = till(NORTH);
    let grain = supplier(&pool, NORTH, "Grain Mill").await?;
    let beans = supplier(&pool, SOUTH, "Beans Co").await?;

    // Owner, admin and a cashier with the Register permission record it; a
    // member without the permission is refused and nothing is written.
    let pick = json!({"supplier_id": grain.to_string(), "supplier_name": "Grain Mill"});
    assert_eq!(
        enter(
            &service,
            actor(NORTH, false, false, None),
            NORTH,
            "denied-01",
            pick.clone()
        )
        .await,
        Err(StatusCode::FORBIDDEN)
    );
    for (key, user) in [
        ("owner-0001", actor(NORTH, true, false, None)),
        ("admin-0001", actor(NORTH, false, true, None)),
        ("cashier-01", cashier(NORTH, north_location)),
    ] {
        let response = enter(&service, user, NORTH, key, pick.clone())
            .await
            .unwrap();
        assert_eq!(entry_supplier(&response), Some(grain), "{key}");
        assert_eq!(response["entry"]["supplier_name"], "Grain Mill", "{key}");
        let (entry, expense, payload) = stored(&pool, NORTH, key).await?;
        assert_eq!((entry, expense), (Some(grain), Some(grain)), "{key}");
        assert_eq!(payload["supplier_id"], json!(grain), "{key}");
    }
    assert_eq!(named(&pool, NORTH, "Grain Mill").await?, [grain]);
    let denied: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pos_cash_movements WHERE business_id=? AND client_entry_id='denied-01'",
    )
    .bind(NORTH)
    .fetch_one(&pool)
    .await?;
    assert_eq!(denied, 0);

    // Another business's supplier id is never used: the typed name is, and
    // the entry is still recorded (an offline entry is never refused).
    let owner = || actor(NORTH, true, false, None);
    let foreign = enter(
        &service,
        owner(),
        NORTH,
        "foreign-01",
        json!({"supplier_id": beans.to_string(), "supplier_name": "Beans Co"}),
    )
    .await
    .unwrap();
    let local_beans = named(&pool, NORTH, "Beans Co").await?;
    assert_eq!(local_beans.len(), 1);
    assert_ne!(local_beans[0], beans);
    assert_eq!(entry_supplier(&foreign), Some(local_beans[0]));
    assert_eq!(
        stored(&pool, NORTH, "foreign-01").await?.0,
        Some(local_beans[0])
    );
    assert_eq!(named(&pool, SOUTH, "Beans Co").await?, [beans]);

    // An unknown id with no name keeps the entry without a supplier.
    let lost = enter(
        &service,
        owner(),
        NORTH,
        "unknown-01",
        json!({"supplier_id": "987654321"}),
    )
    .await
    .unwrap();
    assert_eq!(entry_supplier(&lost), None);
    assert_eq!(stored(&pool, NORTH, "unknown-01").await?.0, None);

    // A typed new name creates one supplier: the same queued entry sent
    // twice at once, two other entries racing it, its later retry, and an
    // entry typing it in another case all end on that one supplier.
    let typed = |name: &str| json!({"supplier_name": name});
    // Open the pool's connections first, so the entries really race.
    let mut open = Vec::new();
    for _ in 0..6 {
        open.push(pool.acquire().await?);
    }
    drop(open);
    let (first, again, other, more) = tokio::join!(
        enter(&service, owner(), NORTH, "typed-0001", typed("Milk Farm")),
        enter(&service, owner(), NORTH, "typed-0001", typed("Milk Farm")),
        enter(&service, owner(), NORTH, "typed-0002", typed("Milk Farm")),
        enter(&service, owner(), NORTH, "typed-0004", typed("Milk Farm")),
    );
    let milk = named(&pool, NORTH, "Milk Farm").await?;
    assert_eq!(milk.len(), 1);
    for response in [
        first.unwrap(),
        again.unwrap(),
        other.unwrap(),
        more.unwrap(),
    ] {
        assert_eq!(entry_supplier(&response), Some(milk[0]));
    }
    let retried = enter(&service, owner(), NORTH, "typed-0001", typed("Milk Farm"))
        .await
        .unwrap();
    assert_eq!(retried["duplicate"], true);
    let lower = enter(&service, owner(), NORTH, "typed-0003", typed(" milk farm "))
        .await
        .unwrap();
    assert_eq!(entry_supplier(&lower), Some(milk[0]));
    assert_eq!(named(&pool, NORTH, "Milk Farm").await?, milk);
    for key in ["typed-0001", "typed-0002", "typed-0003", "typed-0004"] {
        assert_eq!(
            stored(&pool, NORTH, key).await?.1,
            Some(milk[0]),
            "{key} expense"
        );
    }

    // The same name in another business creates that business's own supplier.
    let (south_location, _) = till(SOUTH);
    let south = enter(
        &service,
        cashier(SOUTH, south_location),
        SOUTH,
        "typed-0001",
        typed("Milk Farm"),
    )
    .await
    .unwrap();
    let south_milk = named(&pool, SOUTH, "Milk Farm").await?;
    assert_eq!(south_milk.len(), 1);
    assert_ne!(south_milk[0], milk[0]);
    assert_eq!(entry_supplier(&south), Some(south_milk[0]));
    assert_eq!(named(&pool, NORTH, "Milk Farm").await?, milk);

    // Only an expense names a supplier.
    let drop = json!({
        "client_entry_id": "drop-00001", "type": "drop", "amount": 5, "currency": "USD",
        "branch_id": north_location.to_string(), "session_id": till(NORTH).1.to_string(),
        "supplier_name": "Milk Farm",
    });
    let response = create(
        State(service.clone()),
        Extension(owner()),
        Request::new(axum::body::Body::from(drop.to_string())),
    )
    .await
    .unwrap_or_else(|error| error);
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    cleanup(&pool).await?;
    Ok(())
}
