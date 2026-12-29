//! Waste, staff meals and used in service as the Register records them: the
//! cost comes from the layers the entry used up, once, in the same
//! transaction as the stock.

use super::waste_tests::*;
use super::*;
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange},
    infrastructure::pos::record,
};
use serde_json::{json, Value};
use sqlx::MySqlPool;

const MILK: i64 = 97411;
const SALT: i64 = 97412;
const SYRUP: i64 = 97413;
const TOAST: i64 = 97414;
const B_CASHIER: i64 = 97421;
pub(super) const OTHER_DEVICE: i64 = 97391;
const ORDER: i64 = 97431;
const BACK_ORDER: i64 = 97432;
const B_ORDER: i64 = 97433;

async fn receive(pool: &MySqlPool, product: i64, quantity: f64, cost: &str) {
    sqlx::query("UPDATE erp_products SET cost_price=? WHERE business_id=? AND id=?")
        .bind(cost)
        .bind(A)
        .bind(product)
        .execute(pool)
        .await
        .unwrap();
    let change = StockChange {
        action: StockAction::Receive,
        branch: TILL,
        product,
        quantity,
        note: "delivery".into(),
        employee: DEVICE,
    };
    record(pool, A, change).await.unwrap();
}

/// Milk came in at two prices, salt never had one and syrup is costed in
/// euros. Toast is made of flour, salt and syrup.
pub(super) async fn shop(register: bool) -> MySqlPool {
    let pool = fixtures().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM businesses WHERE id IN ({A},{B});
         INSERT INTO businesses(id,name,owner_id,currency,timezone) VALUES
            ({A},'Stock use',1,'USD','Asia/Beirut'),({B},'Stock use other',1,'USD','UTC');
         DELETE FROM feature_rules WHERE feature_key='app.pos.register' AND description='stock use test';
         INSERT INTO erp_products(id,owner_id,business_id,name,unit,currency,cost_price,track_inventory) VALUES
            ({MILK},{A},{A},'Milk','l','USD',2,1),({SALT},{A},{A},'Salt','g','USD',0,1),
            ({SYRUP},{A},{A},'Syrup','ml','EUR',3,1),({TOAST},{A},{A},'Toast','','USD',0,0);
         INSERT INTO erp_recipes(id,business_id,product_id,version,created_by) VALUES (97461,{A},{TOAST},1,1);
         INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position) VALUES
            ({A},97461,{FLOUR},0.25,0),({A},97461,{SALT},1,1);
         INSERT INTO pos_users(id,owner_id,business_id,user_id,location_id,name,is_active) VALUES
            (97471,{B},{B},{B_CASHIER},{B_TILL},'Foreign',1);
         INSERT INTO pos_orders(id,owner_id,business_id,location_id,order_number) VALUES
            ({ORDER},{A},{A},{TILL},'ORD-1'),({BACK_ORDER},{A},{A},{OTHER_TILL},'ORD-2'),({B_ORDER},{B},{B},{B_TILL},'ORD-3');"
    )))
    .execute(&pool)
    .await
    .unwrap();
    if register {
        let rule = sqlx::query("INSERT INTO feature_rules(feature_key,priority,description,variant,rollout_percentage,enabled) VALUES('app.pos.register',10,'stock use test','true',100,TRUE)")
            .execute(&pool).await.unwrap().last_insert_id();
        sqlx::query("INSERT INTO feature_rule_conditions(rule_id,attribute,operator,value) VALUES(?,'business_id','in',?)")
            .bind(rule).bind(format!("{A},{B}")).execute(&pool).await.unwrap();
    }
    pool
}

pub(super) fn entry(kind: &str, product: i64, quantity: f64, key: &str) -> Value {
    let mut body = json!({
        "branch_id": TILL.to_string(), "product_id": product.to_string(), "quantity": quantity,
        "use_kind": kind, "client_key": key, "from_register": true,
    });
    match kind {
        "waste" => body["reason"] = json!("expired"),
        "staff_meal" => {
            body["reason"] = json!("shift_meal");
            body["related_user_id"] = json!(CASHIER.to_string());
        }
        _ => {}
    }
    body
}
pub(super) fn with(mut body: Value, field: &str, value: impl Into<Value>) -> Value {
    body[field] = value.into();
    body
}

/// Cost, its currency and what is known of it.
async fn cost(pool: &MySqlPool, key: &str) -> (Option<String>, Option<String>, Option<String>) {
    sqlx::query_as(
        "SELECT CAST(cost AS CHAR),CAST(cost_currency AS CHAR),CAST(cost_state AS CHAR)
         FROM pos_stock_uses WHERE business_id=? AND client_key=?",
    )
    .bind(A)
    .bind(key)
    .fetch_one(pool)
    .await
    .unwrap()
}
fn known(amount: &str, state: &str) -> (Option<String>, Option<String>, Option<String>) {
    (Some(amount.into()), Some("USD".into()), Some(state.into()))
}
fn unknown(state: &str) -> (Option<String>, Option<String>, Option<String>) {
    (None, None, Some(state.into()))
}
pub(super) async fn facts(pool: &MySqlPool, b: i64) -> Vec<Value> {
    sqlx::query_scalar::<_, String>(
        "SELECT CAST(payload AS CHAR) FROM pos_outbox WHERE business_id=?
         AND event_type='pos_stock_use_recorded' AND subject_type='pos_stock_use' ORDER BY id",
    )
    .bind(b)
    .fetch_all(pool)
    .await
    .unwrap()
    .iter()
    .map(|payload| serde_json::from_str(payload).unwrap())
    .collect()
}
/// Action, employee, reason, note and what the line says, oldest first.
pub(super) async fn history(pool: &MySqlPool, b: i64) -> Vec<(String, i64, String, String, Value)> {
    sqlx::query_as::<_, (String, i64, String, String, String)>(
        "SELECT action,employee_id,reason,note,CAST(after_state AS CHAR) FROM pos_audit_log
         WHERE business_id=? AND action LIKE 'stock.%' ORDER BY id",
    )
    .bind(b)
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(action, who, reason, note, state)| {
        (
            action,
            who,
            reason,
            note,
            serde_json::from_str(&state).unwrap(),
        )
    })
    .collect()
}
pub(super) async fn count(pool: &MySqlPool, table: &'static str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM {table} WHERE business_id IN ({A},{B})"
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_costs_what_its_layers_cost_once() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    receive(&pool, MILK, 1.0, "2").await;
    receive(&pool, MILK, 10.0, "5.5").await;
    // Today's price is not what the milk cost.
    sqlx::query("UPDATE erp_products SET cost_price=99 WHERE id=?")
        .bind(MILK)
        .execute(&pool)
        .await
        .unwrap();
    let token = s.gate.issue(A, TILL, CASHIER, 97371, DEVICE).unwrap().0;
    let body = with(
        entry("staff_meal", MILK, 3.0, "meal-key-0001"),
        "note",
        "Rana's lunch",
    );
    let (one, two) = tokio::join!(
        waste(&s, owner(A, false), Some(&token), body.clone()),
        waste(&s, owner(A, false), Some(&token), body.clone()),
    );
    let again = waste(&s, owner(A, false), Some(&token), body).await;
    for (status, body) in [&one, &two, &again] {
        assert_eq!(*status, StatusCode::OK, "{body}");
        assert_eq!(body["movement_id"], one.1["movement_id"]);
        // The till never shows a cashier what the stock cost.
        assert!(body.get("cost").is_none(), "{body}");
    }
    assert_eq!(on_hand(&pool, A, MILK).await.unwrap(), 8.0);
    // One litre at 2 and two at 5.50.
    assert_eq!(cost(&pool, "meal-key-0001").await, known("13.000", "full"));
    let facts = facts(&pool, A).await;
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0]["use_kind"], "staff_meal");
    assert_eq!(facts[0]["cost"], "13.000");
    assert_eq!(facts[0]["currency"], "USD");
    assert_eq!(facts[0]["location_id"], TILL);
    let lines = history(&pool, A).await;
    assert_eq!(lines.len(), 1);
    let (action, who, reason, note, state) = &lines[0];
    assert_eq!(
        (action.as_str(), *who, reason.as_str(), note.as_str()),
        ("stock.staff_meal", CASHIER, "shift_meal", "Rana's lunch")
    );
    assert_eq!(state["name"], "Milk");
    assert_eq!(state["quantity"], "3 l");
    assert_eq!(state["staff_name"], "Cashier");
    assert_eq!(state["cost"], "13.000");
    assert_eq!(state["cost_currency"], "USD");
    assert_eq!(state["cost_state"], "full");
    // The other business has nothing of it.
    assert!(history(&pool, B).await.is_empty());
    // A meal is neither cash nor pay.
    assert_eq!(count(&pool, "pos_cash_movements").await, 0);
    assert_eq!(count(&pool, "hr_payroll_records").await, 0);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_without_a_known_cost_tells_finance_nothing() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    receive(&pool, SALT, 100.0, "0").await;
    receive(&pool, SYRUP, 100.0, "3").await;
    let send = |body: Value| {
        let s = s.clone();
        async move {
            let (status, answer) = waste(&s, owner(A, false), None, body).await;
            assert_eq!(status, StatusCode::OK, "{answer}");
        }
    };
    send(entry("waste", SALT, 4.0, "cost-key-0001")).await;
    assert_eq!(cost(&pool, "cost-key-0001").await, unknown("none"));
    send(entry("waste", SYRUP, 4.0, "cost-key-0002")).await;
    assert_eq!(
        cost(&pool, "cost-key-0002").await,
        unknown("other_currency")
    );
    assert!(facts(&pool, A).await.is_empty());
    let lines = history(&pool, A).await;
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].0, "stock.wasted");
    assert_eq!(lines[0].4["cost_state"], "none");
    assert!(lines[0].4.get("cost").is_none());
    assert_eq!(lines[1].4["cost_state"], "other_currency");

    // Toast: half a unit of flour at 2, and salt nobody knows the cost of.
    send(entry("used_in_service", TOAST, 2.0, "cost-key-0003")).await;
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 99.5);
    assert_eq!(on_hand(&pool, A, SALT).await.unwrap(), 94.0);
    assert_eq!(
        cost(&pool, "cost-key-0003").await,
        known("1.000", "partial")
    );
    let sent = facts(&pool, A).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["use_kind"], "used_in_service");
    assert_eq!(sent[0]["cost"], "1.000");

    // A recipe whose other ingredient is gone or no longer counted is not fully costed either.
    for (index, sql) in [
        "UPDATE erp_products SET track_inventory=0 WHERE id=97412",
        "DELETE FROM erp_products WHERE id=97412",
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query(sql).execute(&pool).await.unwrap();
        let key = format!("cost-key-001{index}");
        send(entry("waste", TOAST, 2.0, &key)).await;
        assert_eq!(cost(&pool, &key).await, known("1.000", "partial"), "{sql}");
    }
    // Thousandths are rounded once, on the total.
    send(entry("waste", FLOUR, 0.333, "cost-key-0020")).await;
    assert_eq!(cost(&pool, "cost-key-0020").await, known("0.666", "full"));
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_goes_below_zero_only_for_the_register() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    receive(&pool, SALT, 1.0, "1").await;
    // The Inventory screen has a manager in front of it, who can fix the number.
    let mut typed = entry("waste", TOAST, 4.0, "zero-key-0001");
    typed["from_register"] = json!(false);
    let (status, _) = waste(&s, owner(A, false), None, typed).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 100.0);
    assert_eq!(count(&pool, "pos_stock_uses").await, 0);

    // Four toasts were wasted, whatever the count says about the salt.
    let body = entry("waste", TOAST, 4.0, "zero-key-0001");
    let (status, answer) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 99.0);
    assert_eq!(on_hand(&pool, A, SALT).await.unwrap(), -3.0);
    // One unit of flour at 2 and the one salt that had a layer.
    assert_eq!(
        cost(&pool, "zero-key-0001").await,
        known("3.000", "partial")
    );
    let line = history(&pool, A).await.pop().unwrap().4;
    assert_eq!(line["stock_state"], "below_zero");

    // The next delivery fills the gap first, so it opens a layer for the rest only.
    receive(&pool, SALT, 5.0, "4").await;
    let body = entry("waste", SALT, 3.0, "zero-key-0002");
    let (status, _) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(on_hand(&pool, A, SALT).await.unwrap(), -1.0);
    assert_eq!(
        cost(&pool, "zero-key-0002").await,
        known("8.000", "partial")
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_kinds_need_the_register_but_waste_does_not() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let recorded = entry("staff_meal", FLOUR, 1.0, "flag-key-0001");
    let (status, first) = waste(&s, owner(A, false), None, recorded.clone()).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    sqlx::query("DELETE FROM feature_rules WHERE description='stock use test'")
        .execute(&pool)
        .await
        .unwrap();
    // The answer to a lost reply stays the same after the Register is turned off.
    let (status, again) = waste(&s, owner(A, false), None, recorded).await;
    assert_eq!(
        (status, &again["duplicate"]),
        (StatusCode::OK, &json!(true))
    );
    for kind in ["staff_meal", "used_in_service"] {
        let body = entry(kind, FLOUR, 1.0, "flag-key-0002");
        let (status, _) = waste(&s, owner(A, false), None, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{kind}");
    }
    assert_eq!(count(&pool, "pos_stock_uses").await, 1);
    // Waste worked before the Register did. Its cost is kept but not posted.
    let body = json!({"branch_id": TILL.to_string(), "product_id": FLOUR.to_string(),
        "quantity": 1.0, "reason": "expired", "client_key": "flag-key-0003"});
    let (status, _) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cost(&pool, "flag-key-0003").await, known("2.000", "full"));
    assert_eq!(facts(&pool, A).await.len(), 1);
    assert_eq!(history(&pool, A).await.len(), 2);
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 98.0);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_names_people_and_orders_of_this_location() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let meal = |user: i64, key: &str| {
        with(
            entry("staff_meal", FLOUR, 1.0, key),
            "related_user_id",
            user.to_string(),
        )
    };
    let service_use = |order: i64, key: &str| {
        with(
            entry("used_in_service", FLOUR, 1.0, key),
            "order_id",
            order.to_string(),
        )
    };
    let mut nobody = entry("staff_meal", FLOUR, 1.0, "who-key-0001");
    nobody.as_object_mut().unwrap().remove("related_user_id");
    let mut without_reason = entry("staff_meal", FLOUR, 1.0, "who-key-0001");
    without_reason.as_object_mut().unwrap().remove("reason");
    let mut typed = entry("staff_meal", FLOUR, 1.0, "who-key-0001");
    typed["from_register"] = json!(false);
    for (what, body, expected) in [
        ("a meal for nobody", nobody, StatusCode::BAD_REQUEST),
        ("no reason", without_reason, StatusCode::BAD_REQUEST),
        ("not from the Register", typed, StatusCode::BAD_REQUEST),
        (
            "Other without a note",
            with(
                entry("waste", FLOUR, 1.0, "who-key-0001"),
                "reason",
                "other",
            ),
            StatusCode::BAD_REQUEST,
        ),
        (
            "a kind nobody knows",
            entry("gift", FLOUR, 1.0, "who-key-0001"),
            StatusCode::BAD_REQUEST,
        ),
        (
            "someone eating waste",
            with(
                entry("waste", FLOUR, 1.0, "who-key-0001"),
                "related_user_id",
                CASHIER.to_string(),
            ),
            StatusCode::BAD_REQUEST,
        ),
        (
            "another business's employee",
            meal(B_CASHIER, "who-key-0001"),
            StatusCode::NOT_FOUND,
        ),
        (
            "another business's order",
            service_use(B_ORDER, "who-key-0001"),
            StatusCode::NOT_FOUND,
        ),
        (
            "another location's order",
            service_use(BACK_ORDER, "who-key-0001"),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, body) = waste(&s, owner(A, false), None, body).await;
        assert_eq!(status, expected, "{what}: {body}");
    }
    assert_eq!(count(&pool, "pos_stock_uses").await, 0);
    assert!(history(&pool, A).await.is_empty());
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 100.0);

    // Someone who left the roster since still ate: kept, and marked.
    let (status, body) = waste(&s, owner(A, false), None, meal(LEFT, "who-key-0002")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = waste(
        &s,
        owner(A, false),
        None,
        service_use(ORDER, "who-key-0003"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lines = history(&pool, A).await;
    assert_eq!(lines[0].4["staff_name"], "Left");
    assert_eq!(lines[0].4["staff_state"], "left");
    assert_eq!(lines[1].0, "stock.used_in_service");
    assert_eq!(lines[1].4["order_number"], "ORD-1");
    let kept: Vec<(Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT related_user_id,order_id FROM pos_stock_uses WHERE business_id=? ORDER BY id",
    )
    .bind(A)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, [(Some(LEFT), None), (None, Some(ORDER))]);
    // The same key for another person is another entry.
    let (status, _) = waste(&s, owner(A, false), None, meal(CASHIER, "who-key-0002")).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The answer to a lost reply outlives the order it named.
    sqlx::query("DELETE FROM pos_orders WHERE id=?")
        .bind(ORDER)
        .execute(&pool)
        .await
        .unwrap();
    let (status, _) = waste(
        &s,
        owner(A, false),
        None,
        service_use(ORDER, "who-key-0003"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_sent_later_keeps_its_time_and_its_person() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let now = chrono::Utc::now();
    let at = |body: Value, when: chrono::DateTime<chrono::Utc>| {
        with(body, "occurred_at", when.to_rfc3339())
    };
    // The PIN sign-in ran out an hour ago; the entries are from before that.
    let while_signed_in = now - chrono::Duration::hours(3);
    let cashier = expired(CASHIER, 97371);
    let left = expired(LEFT, 97372);
    let (status, _) = waste(
        &s,
        owner(A, false),
        Some(&cashier),
        entry("waste", FLOUR, 1.0, "late-key-0001"),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for (token, key) in [(&cashier, "late-key-0001"), (&left, "late-key-0002")] {
        let body = at(entry("waste", FLOUR, 1.0, key), while_signed_in);
        let (status, answer) = waste(&s, owner(A, false), Some(token), body).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    let lines = history(&pool, A).await;
    assert_eq!((lines[0].1, lines[1].1), (CASHIER, LEFT));
    assert!(lines[0].4.get("actor_state").is_none());
    assert_eq!(lines[1].4["actor_state"], "left");

    for (when, expected) in [
        (now - chrono::Duration::days(8), StatusCode::BAD_REQUEST),
        (now + chrono::Duration::minutes(20), StatusCode::BAD_REQUEST),
        (now - chrono::Duration::days(6), StatusCode::OK),
    ] {
        let body = at(entry("waste", FLOUR, 1.0, "late-key-0003"), when);
        let (status, answer) = waste(&s, owner(A, false), None, body).await;
        assert_eq!(status, expected, "{when}: {answer}");
    }

    // The answer was lost and the till asks again after more than a week.
    let days_ago = |days| now - chrono::Duration::days(days);
    sqlx::query("UPDATE pos_stock_uses SET occurred_at=? WHERE client_key='late-key-0003'")
        .bind(days_ago(9).naive_utc())
        .execute(&pool)
        .await
        .unwrap();
    let before = on_hand(&pool, A, FLOUR).await.unwrap();
    let late = |key: &str, days| at(entry("waste", FLOUR, 1.0, key), days_ago(days));
    let (status, answer) = waste(
        &s,
        owner(A, false),
        Some(&cashier),
        late("late-key-0003", 9),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["duplicate"], true);
    // A till account that records only through a PIN asks again too, but not from elsewhere.
    for (location, expected) in [
        (TILL, StatusCode::OK),
        (OTHER_TILL, StatusCode::BAD_REQUEST),
    ] {
        let till = member(A, DEVICE, &[], location);
        let (status, answer) = waste(&s, till, Some(&cashier), late("late-key-0003", 9)).await;
        assert_eq!(status, expected, "{answer}");
    }
    for (body, expected) in [
        (late("late-key-0003", 8), StatusCode::CONFLICT),
        (late("late-key-0003", 2), StatusCode::CONFLICT),
        (
            with(late("late-key-0003", 9), "reason", "spilled"),
            StatusCode::CONFLICT,
        ),
        (late("late-key-0009", 9), StatusCode::BAD_REQUEST),
    ] {
        let (status, answer) = waste(&s, owner(A, false), None, body).await;
        assert_eq!(status, expected, "{answer}");
    }
    // An account that may only record through a PIN does not hear that the key is taken.
    let till = member(A, DEVICE, &[], TILL);
    let (status, _) = waste(&s, till, None, late("late-key-0003", 8)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), before);

    // The Inventory form keeps its key while the reason can still be edited.
    for (reason, duplicate) in [("expired", false), ("expired today", true)] {
        let mut typed = with(
            entry("waste", FLOUR, 1.0, "late-key-0010"),
            "reason",
            reason,
        );
        typed["from_register"] = json!(false);
        let (status, answer) = waste(&s, owner(A, false), None, typed).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["duplicate"] == true, duplicate);
    }
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), before - 1.0);

    // 22:30 UTC is already the next day in Beirut.
    let evening = (now - chrono::Duration::days(2))
        .date_naive()
        .and_hms_opt(22, 30, 0)
        .unwrap()
        .and_utc();
    let body = at(entry("waste", FLOUR, 1.0, "late-key-0004"), evening);
    let (status, _) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK);
    let next_day = evening.date_naive().succ_opt().unwrap().to_string();
    let fact = facts(&pool, A).await.pop().unwrap();
    assert_eq!(fact["occurred_on"], next_day);
    let stored: chrono::NaiveDateTime = sqlx::query_scalar(
        "SELECT occurred_at FROM pos_stock_uses WHERE client_key='late-key-0004'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, evening.naive_utc());

    // The product was turned off, or is no longer counted, since the entry was made.
    sqlx::query("UPDATE erp_products SET is_active=0 WHERE id=?")
        .bind(FLOUR)
        .execute(&pool)
        .await
        .unwrap();
    let before = on_hand(&pool, A, FLOUR).await.unwrap();
    let mut typed = entry("waste", FLOUR, 1.0, "late-key-0005");
    typed["from_register"] = json!(false);
    let (status, _) = waste(&s, owner(A, false), None, typed).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let body = entry("waste", FLOUR, 1.0, "late-key-0005");
    let (status, answer) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), before - 1.0);
    let line = history(&pool, A).await.pop().unwrap().4;
    assert_eq!(line["product_state"], "inactive");
    sqlx::query("UPDATE erp_products SET track_inventory=0 WHERE id=?")
        .bind(FLOUR)
        .execute(&pool)
        .await
        .unwrap();
    let body = entry("waste", FLOUR, 1.0, "late-key-0006");
    let (status, answer) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), before - 1.0);
    let line = history(&pool, A).await.pop().unwrap().4;
    assert_eq!(line["stock_state"], "not_counted");
    assert_eq!(cost(&pool, "late-key-0006").await, unknown("none"));
}

/// The first answer was lost and the till has been signed in with another account since, so the PIN
/// sign-in kept with the entry no longer counts. Refusing it would have it typed a second time.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_sent_again_from_another_account_is_known() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let token = s.gate.issue(A, TILL, CASHIER, 97371, DEVICE).unwrap().0;
    let now = chrono::Utc::now().to_rfc3339();
    let body = |key: &str| with(entry("waste", FLOUR, 2.0, key), "occurred_at", now.as_str());
    let first_till = member(A, DEVICE, &[], TILL);
    let (status, first) = waste(&s, first_till, Some(&token), body("again-key-0001")).await;
    assert_eq!(status, StatusCode::OK, "{first}");

    let here = || member(A, OTHER_DEVICE, &[], TILL);
    let (status, again) = waste(&s, here(), Some(&token), body("again-key-0001")).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["duplicate"], true);
    assert_eq!(again["movement_id"], first["movement_id"]);

    // Nothing else tells whether a key is taken: it reads as a new entry does, which is refused.
    let refused = waste(&s, here(), Some(&token), body("again-key-0002")).await;
    assert_eq!(refused.0, StatusCode::UNAUTHORIZED, "{}", refused.1);
    let other_quantity = with(body("again-key-0001"), "quantity", 3.0);
    let guess = waste(&s, here(), Some(&token), other_quantity).await;
    assert_eq!(guess, refused);
    // Nor does an account of another location learn anything from the whole entry.
    let elsewhere = || member(A, OTHER_DEVICE, &[], OTHER_TILL);
    let unknown = waste(&s, elsewhere(), Some(&token), body("again-key-0002")).await;
    let known = waste(&s, elsewhere(), Some(&token), body("again-key-0001")).await;
    assert!(!known.0.is_success(), "{}", known.1);
    assert_eq!(known, unknown);

    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 98.0);
    assert_eq!(count(&pool, "pos_stock_uses").await, 1);
    assert_eq!(history(&pool, A).await.len(), 1);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_belongs_to_a_granted_location() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let cases = [
        ("owner", owner(A, false), StatusCode::OK),
        ("admin", owner(A, true), StatusCode::OK),
        (
            "cashier here",
            member(A, DEVICE, &["pos:register:use"], TILL),
            StatusCode::OK,
        ),
        (
            "cashier of another location",
            member(A, DEVICE, &["pos:register:use"], OTHER_TILL),
            StatusCode::FORBIDDEN,
        ),
        (
            "member without the role",
            member(A, DEVICE, &[], TILL),
            StatusCode::FORBIDDEN,
        ),
    ];
    for kind in ["waste", "staff_meal", "used_in_service"] {
        for (index, (who, user, expected)) in cases.iter().enumerate() {
            let body = entry(kind, FLOUR, 1.0, &format!("{kind}-{index}-key"));
            let (status, answer) = waste(&s, user.clone(), None, body).await;
            assert_eq!(status, *expected, "{kind}, {who}: {answer}");
        }
    }
    assert_eq!(on_hand(&pool, A, FLOUR).await.unwrap(), 91.0);
    // Another business's till is not found by an owner of this one.
    let body = with(
        entry("waste", FLOUR, 1.0, "place-key-0001"),
        "branch_id",
        B_TILL.to_string(),
    );
    let (status, _) = waste(&s, owner(A, false), None, body).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// The stock movement list says what each use was for.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_shows_its_kind_in_the_movement_list() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    for (kind, key) in [
        ("waste", "list-key-0001"),
        ("staff_meal", "list-key-0002"),
        ("used_in_service", "list-key-0003"),
    ] {
        let (status, _) = waste(&s, owner(A, false), None, entry(kind, FLOUR, 1.0, key)).await;
        assert_eq!(status, StatusCode::OK);
    }
    let kinds = s
        .catalog
        .movements(A, TILL, FLOUR)
        .await
        .unwrap()
        .into_iter()
        .map(|movement| movement.r#type)
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["used_in_service", "staff_meal", "waste", "receive"]);
}

/// The picker offers what takes something out of stock, by its own count or by its recipe's.
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn stock_use_picker_offers_only_what_takes_stock() {
    let _serial = SERIAL.lock().await;
    let pool = shop(true).await;
    let s = service(&pool, SECRET);
    let offered = |takes_stock: bool| {
        let s = s.clone();
        async move {
            let page = crate::domain::Page {
                business: A,
                location: TILL,
                party: 0,
                limit: 100,
                offset: 0,
            };
            let list = s.catalog.products(page, "", takes_stock).await.unwrap();
            list.products.iter().map(|p| p.id).collect::<Vec<_>>()
        }
    };
    let picked = offered(true).await;
    // Toast itself is not counted, but its flour is.
    for id in [MILK, FLOUR, TOAST] {
        assert!(picked.contains(&id), "{id} in {picked:?}");
    }
    // Once nothing in the recipe is counted, recording toast would take nothing.
    sqlx::query("UPDATE erp_products SET track_inventory=0 WHERE id IN (?,?)")
        .bind(FLOUR)
        .bind(SALT)
        .execute(&pool)
        .await
        .unwrap();
    let picked = offered(true).await;
    assert!(picked.contains(&MILK));
    assert!(!picked.contains(&TOAST) && !picked.contains(&FLOUR));
    assert!(offered(false).await.contains(&TOAST));
}
