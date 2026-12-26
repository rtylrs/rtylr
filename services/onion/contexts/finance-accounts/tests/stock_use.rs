use chrono::NaiveDateTime;
use onion_finance_accounts::infrastructure::stock_use::{
    replay_held_stock_use_facts, StockUseSubscriber, FACT_TYPE,
};
use onion_platform::backplane::Backplane;
use onion_platform::eventbus::{Event, EventSubscriber, Publisher};
use serde_json::{json, Value};
use sqlx::MySqlPool;
use std::sync::Arc;

/// The replay reads every business, so these tests take turns.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const A: i64 = 9_614_001;
const B: i64 = 9_614_002;

async fn pool() -> MySqlPool {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for sql in [
        "DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id IN (?,?)",
        "DELETE FROM finance_journal_entries WHERE business_id IN (?,?)",
        "DELETE FROM finance_accounts WHERE business_id IN (?,?)",
        "DELETE FROM platform_events WHERE business_id IN (?,?)",
    ] {
        sqlx::query(sql).bind(A).bind(B).execute(&pool).await.unwrap();
    }
    pool
}
fn event(business_id: i64, id: i64, kind: &str, cost: &str) -> Event {
    Event {
        id: 0,
        business_id,
        event_type: FACT_TYPE.into(),
        subject_type: "pos_stock_use".into(),
        subject_id: id,
        occurred_at: NaiveDateTime::default(),
        payload: json!({"use_kind": kind, "location_id": 4, "location_name": "Hamra",
            "product_name": "Milk", "quantity": "3 l", "cost": cost, "currency": "USD",
            "occurred_on": "2026-12-20"})
        .to_string(),
        dedupe_key: String::new(),
    }
}
async fn dispatch(pool: &MySqlPool, event: &Event) -> Result<(), String> {
    StockUseSubscriber::new(pool.clone(), Arc::new(Backplane::from_env().unwrap()))
        .dispatch_event(event)
        .await
}
/// Code, account name, debit, credit, day and description of every line.
async fn journal(pool: &MySqlPool, b: i64) -> Vec<Value> {
    sqlx::query_as::<_, (String, String, String, String, String, String)>(
        "SELECT a.code,a.name,CAST(l.debit AS CHAR),CAST(l.credit AS CHAR),CAST(e.date AS CHAR),e.description
         FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id=e.id
         JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id
         WHERE e.business_id=? AND e.source_type='pos_stock_use' AND a.type='expense' ORDER BY l.id",
    )
    .bind(b)
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|line| json!(line))
    .collect()
}
fn posted(code: &str, name: &str, cost: &str) -> Vec<Value> {
    let description = format!("{name} at Hamra: 3 l Milk");
    vec![
        json!([code, name, cost, "0.000", "2026-12-20", description]),
        json!([
            "6390",
            "Stock used, moved from purchases",
            "0.000",
            cost,
            "2026-12-20",
            description
        ]),
    ]
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn each_stock_use_posts_its_cost_once_in_its_own_business() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    for (id, kind, code, name) in [
        (1, "waste", "6300", "Waste"),
        (2, "staff_meal", "6310", "Staff meals"),
        (3, "used_in_service", "6320", "Used in service"),
    ] {
        let fact = event(A, id, kind, "13.005");
        let before = journal(&pool, A).await.len();
        for _ in 0..3 {
            dispatch(&pool, &fact).await.unwrap();
        }
        assert_eq!(
            journal(&pool, A).await[before..],
            posted(code, name, "13.005")
        );
    }
    assert!(journal(&pool, B).await.is_empty());
    // The same entry id in another business is that business's own entry.
    dispatch(&pool, &event(B, 1, "waste", "2.500"))
        .await
        .unwrap();
    assert_eq!(journal(&pool, B).await, posted("6300", "Waste", "2.500"));
    assert_eq!(journal(&pool, A).await.len(), 6);

    // Nothing known, nothing posted.
    dispatch(&pool, &event(A, 4, "waste", "0.000"))
        .await
        .unwrap();
    assert!(dispatch(&pool, &event(A, 5, "gift", "1.000"))
        .await
        .is_err());
    assert_eq!(journal(&pool, A).await.len(), 6);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_code_the_business_uses_for_something_else_waits_for_the_owner() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let since = chrono::Utc::now().naive_utc() - chrono::Duration::hours(1);
    let rent = sqlx::query("INSERT INTO finance_accounts(owner_id,business_id,name,code,type,currency,balance,is_active) VALUES(?,?,'Rent','6300','expense','USD',0,1)")
        .bind(A).bind(A).execute(&pool).await.unwrap().last_insert_id();
    let mut fact = event(A, 1, "waste", "4.000");
    fact.dedupe_key = format!("pos:{FACT_TYPE}:pos_stock_use:{A}:1");
    Publisher::new(pool.clone())
        .record(fact.clone())
        .await
        .unwrap();
    // Taken, so it does not hold up the other businesses' events, and nothing lands in the rent.
    dispatch(&pool, &fact).await.unwrap();
    sqlx::query("UPDATE platform_events SET dispatched_at=NOW() WHERE business_id=?")
        .bind(A)
        .execute(&pool)
        .await
        .unwrap();
    assert!(journal(&pool, A).await.is_empty());
    let outcome = replay_held_stock_use_facts(&pool, since).await;
    assert_eq!((outcome.result.posted, outcome.result.failed), (0, 1));
    assert!(outcome.errors[0].contains("Rent"), "{:?}", outcome.errors);

    // The owner moves the rent, and the replay posts what waited, once.
    sqlx::query("UPDATE finance_accounts SET code='6100' WHERE id=?")
        .bind(rent)
        .execute(&pool)
        .await
        .unwrap();
    for expected in [1, 0] {
        let outcome = replay_held_stock_use_facts(&pool, since).await;
        assert_eq!(
            (outcome.result.posted, outcome.result.failed),
            (expected, 0),
            "{:?}",
            outcome.errors
        );
    }
    assert_eq!(journal(&pool, A).await, posted("6300", "Waste", "4.000"));

    // What is posted stays quiet when its code is given to something else, and
    // however many entries wait for the code, it is reported once.
    sqlx::query("UPDATE finance_accounts SET code=CASE code WHEN '6300' THEN '6305' ELSE '6300' END WHERE business_id=? AND code IN ('6300','6100')")
        .bind(A)
        .execute(&pool)
        .await
        .unwrap();
    let outcome = replay_held_stock_use_facts(&pool, since).await;
    assert_eq!((outcome.result.posted, outcome.result.failed), (0, 0));
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    for id in [3, 4] {
        let mut waiting = event(A, id, "waste", "1.000");
        waiting.dedupe_key = format!("pos:{FACT_TYPE}:pos_stock_use:{A}:{id}");
        Publisher::new(pool.clone()).record(waiting).await.unwrap();
    }
    sqlx::query("UPDATE platform_events SET dispatched_at=NOW() WHERE business_id=?")
        .bind(A)
        .execute(&pool)
        .await
        .unwrap();
    let outcome = replay_held_stock_use_facts(&pool, since).await;
    assert_eq!((outcome.result.posted, outcome.result.failed), (0, 2));
    assert_eq!(outcome.errors.len(), 1, "{:?}", outcome.errors);
    sqlx::query("UPDATE finance_accounts SET code=CASE code WHEN '6305' THEN '6300' ELSE '6100' END WHERE business_id=? AND code IN ('6300','6305')")
        .bind(A)
        .execute(&pool)
        .await
        .unwrap();
    let outcome = replay_held_stock_use_facts(&pool, since).await;
    assert_eq!((outcome.result.posted, outcome.result.failed), (2, 0));

    // Renaming the account these entries use does not stop the next one.
    sqlx::query(
        "UPDATE finance_accounts SET name='Spoiled food' WHERE business_id=? AND code='6300'",
    )
    .bind(A)
    .execute(&pool)
    .await
    .unwrap();
    dispatch(&pool, &event(A, 2, "waste", "1.000"))
        .await
        .unwrap();
    assert_eq!(journal(&pool, A).await.len(), 8);
}
