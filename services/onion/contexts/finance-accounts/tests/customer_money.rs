use chrono::NaiveDateTime;
use onion_finance_accounts::infrastructure::customer_money::{
    replay_held_customer_money_facts, CustomerMoneySubscriber,
};
use onion_finance_accounts::infrastructure::Store;
use onion_platform::backplane::Backplane;
use onion_platform::eventbus::{Event, EventSubscriber, Publisher};
use onion_pos_store_credit::infrastructure::{facts::record_fact, Ledger};
use sqlx::MySqlPool;
use std::sync::Arc;

/// The replay reads every business, so these tests take turns.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

type Line = (String, String, String, String);

async fn pool() -> MySqlPool {
    MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}
fn list(businesses: &[i64]) -> String {
    businesses
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(",")
}
async fn clean(pool: &MySqlPool, businesses: &[i64]) {
    let ids = list(businesses);
    for sql in [
        format!("DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id IN ({ids})"),
        format!("DELETE FROM finance_journal_entries WHERE business_id IN ({ids})"),
        format!("DELETE FROM finance_accounts WHERE business_id IN ({ids})"),
        format!("DELETE FROM finance_payments WHERE business_id IN ({ids})"),
        format!("DELETE FROM finance_customer_payments WHERE business_id IN ({ids})"),
        format!("DELETE FROM finance_invoices WHERE business_id IN ({ids})"),
        format!("DELETE FROM pos_store_credit_transactions WHERE business_id IN ({ids})"),
        format!("DELETE FROM pos_store_credit WHERE business_id IN ({ids})"),
        format!("DELETE FROM pos_cash_movements WHERE business_id IN ({ids})"),
        format!("DELETE FROM pos_outbox WHERE business_id IN ({ids})"),
        format!("DELETE FROM platform_events WHERE business_id IN ({ids})"),
        format!("DELETE FROM pos_locations WHERE business_id IN ({ids})"),
        format!("DELETE FROM crm_customers WHERE business_id IN ({ids})"),
        format!("DELETE FROM feature_rules WHERE feature_key='app.pos.register' AND description='customer money test {ids}'"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).execute(pool).await.unwrap();
    }
}
/// Turns the Register's Finance posting on for these businesses only.
async fn register_on(pool: &MySqlPool, businesses: &[i64]) {
    let ids = list(businesses);
    let enabled: bool = sqlx::query_scalar(
        "SELECT enabled FROM feature_flags WHERE feature_key='app.pos.register'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(
        enabled,
        "the migrated flag must be switched on for its rules"
    );
    let rule = sqlx::query("INSERT INTO feature_rules(feature_key,priority,description,variant,rollout_percentage,enabled) VALUES('app.pos.register',10,?,'true',100,TRUE)")
        .bind(format!("customer money test {ids}"))
        .execute(pool)
        .await
        .unwrap()
        .last_insert_id();
    sqlx::query("INSERT INTO feature_rule_conditions(rule_id,attribute,operator,value) VALUES(?,'business_id','in',?)")
        .bind(rule)
        .bind(ids)
        .execute(pool)
        .await
        .unwrap();
}
async fn shop(pool: &MySqlPool, b: i64, location: i64, name: &str, customer: i64) {
    sqlx::query("INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES(?,?,?,?)")
        .bind(location)
        .bind(b)
        .bind(b)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO crm_customers(id,owner_id,business_id,first_name) VALUES(?,?,?,'Zoë')",
    )
    .bind(customer)
    .bind(b)
    .bind(b)
    .execute(pool)
    .await
    .unwrap();
}
#[allow(clippy::too_many_arguments)]
async fn entry(
    pool: &MySqlPool,
    b: i64,
    id: i64,
    location: i64,
    kind: &str,
    method: &str,
    amount: &str,
    currency: &str,
    customer: i64,
) {
    sqlx::query("INSERT INTO pos_cash_movements(id,business_id,branch_id,session_id,employee_id,recorded_by_user_id,type,amount,currency,payment_method,customer_id,from_place,to_place,occurred_at)
        VALUES(?,?,?,1,1,1,?,?,?,?,?,'outside',IF(?='cash','drawer','outside'),'2026-12-20 10:00:00')")
        .bind(id).bind(b).bind(location).bind(kind).bind(amount).bind(currency).bind(method).bind(customer).bind(method)
        .execute(pool).await.unwrap();
}
async fn invoice(pool: &MySqlPool, b: i64, id: i64, customer: i64, total: &str) {
    sqlx::query("INSERT INTO finance_invoices(id,owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency)
        VALUES(?,?,?,?,CONCAT('T-',?),'Zoë','sent','2026-12-01','2026-12-10',?,0,?,'USD')")
        .bind(id).bind(b).bind(b).bind(customer).bind(id).bind(total).bind(total)
        .execute(pool).await.unwrap();
}
fn subscriber(pool: &MySqlPool) -> CustomerMoneySubscriber {
    CustomerMoneySubscriber::new(pool.clone(), Arc::new(Backplane::from_env().unwrap()))
}
/// Moves these businesses' till facts into the event log, as the worker's
/// relay does, without touching any other business's facts.
async fn relay(pool: &MySqlPool, businesses: &[i64]) {
    let rows = sqlx::query_as::<_, (u64, i64, String, String, i64, String, String, NaiveDateTime)>(sqlx::AssertSqlSafe(format!(
        "SELECT id,business_id,event_type,subject_type,subject_id,CAST(payload AS CHAR),dedupe_key,CAST(occurred_at AS DATETIME)
         FROM pos_outbox WHERE relayed_at IS NULL AND business_id IN ({}) ORDER BY id",
        list(businesses)
    )))
    .fetch_all(pool)
    .await
    .unwrap();
    for (id, business_id, event_type, subject_type, subject_id, payload, key, occurred_at) in rows {
        Publisher::new(pool.clone())
            .record(Event {
                id: 0,
                business_id,
                event_type,
                subject_type,
                subject_id,
                occurred_at,
                payload,
                dedupe_key: format!("pos:{key}"),
            })
            .await
            .unwrap();
        sqlx::query("UPDATE pos_outbox SET relayed_at=NOW() WHERE id=?")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }
}
async fn events(pool: &MySqlPool, businesses: &[i64], pending: bool) -> Vec<Event> {
    sqlx::query_as::<_, (u64, i64, String, String, i64, String, NaiveDateTime)>(sqlx::AssertSqlSafe(format!(
        "SELECT id,business_id,event_type,subject_type,subject_id,CAST(payload AS CHAR),CAST(occurred_at AS DATETIME)
         FROM platform_events WHERE business_id IN ({}) AND event_type='pos_store_credit_recorded'
           AND (dispatched_at IS NULL OR NOT ?) ORDER BY id",
        list(businesses)
    )))
    .bind(pending)
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(id, business_id, event_type, subject_type, subject_id, payload, occurred_at)| Event {
        id,
        business_id,
        event_type,
        subject_type,
        subject_id,
        occurred_at,
        payload,
        dedupe_key: String::new(),
    })
    .collect()
}
async fn dispatch(pool: &MySqlPool, events: &[Event]) {
    let subscriber = subscriber(pool);
    for event in events {
        subscriber.dispatch_event(event).await.unwrap();
        sqlx::query(
            "UPDATE platform_events SET dispatched_at=NOW() WHERE id=? AND dispatched_at IS NULL",
        )
        .bind(event.id)
        .execute(pool)
        .await
        .unwrap();
    }
}
async fn relay_and_dispatch(pool: &MySqlPool, businesses: &[i64]) {
    relay(pool, businesses).await;
    let pending = events(pool, businesses, true).await;
    dispatch(pool, &pending).await;
}
/// The store credit row a till entry wrote.
async fn credit_id(pool: &MySqlPool, b: i64, entry: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT id FROM pos_store_credit_transactions WHERE business_id=? AND client_ref=?",
    )
    .bind(b)
    .bind(format!("pos-register-{entry}"))
    .fetch_one(pool)
    .await
    .unwrap()
}
async fn lines(pool: &MySqlPool, b: i64, source: &str, id: i64) -> Vec<Line> {
    sqlx::query_as(
        "SELECT a.code,a.currency,CAST(l.debit AS CHAR),CAST(l.credit AS CHAR)
         FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id=e.id
         JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id
         WHERE e.business_id=? AND e.source_type=? AND e.source_id=? AND e.status='posted'
         ORDER BY l.id",
    )
    .bind(b)
    .bind(source)
    .bind(id)
    .fetch_all(pool)
    .await
    .unwrap()
}
fn pair(debit: &str, credit: &str, currency: &str, amount: &str) -> Vec<Line> {
    vec![
        (debit.into(), currency.into(), amount.into(), "0.000".into()),
        (
            credit.into(),
            currency.into(),
            "0.000".into(),
            amount.into(),
        ),
    ]
}
async fn count(pool: &MySqlPool, sql: &str, b: i64) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(b)
        .fetch_one(pool)
        .await
        .unwrap()
}
async fn entries(pool: &MySqlPool, b: i64) -> i64 {
    count(
        pool,
        "SELECT COUNT(*) FROM finance_journal_entries WHERE business_id=?",
        b,
    )
    .await
}
async fn foreign_lines(pool: &MySqlPool, businesses: &[i64]) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id
         JOIN finance_accounts a ON a.id=l.account_id
         WHERE e.business_id IN ({}) AND a.business_id<>e.business_id",
        list(businesses)
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn deposits_and_tab_payments_post_once_to_the_drawer_and_customer_credit() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let (a, b) = (9_613_001_i64, 9_613_002_i64);
    let (hamra, achrafieh) = (9_613_101_i64, 9_613_102_i64);
    let (zoe, sami) = (9_613_201_i64, 9_613_202_i64);
    clean(&pool, &[a, b]).await;
    register_on(&pool, &[a, b]).await;
    shop(&pool, a, hamra, "Hamra", zoe).await;
    shop(&pool, b, achrafieh, "Achrafieh", sami).await;

    // A tab payment from before this release: one already in the journal,
    // one Finance has not posted yet. Neither names a till location.
    invoice(&pool, a, a * 100 + 90, zoe, "3.00").await;
    invoice(&pool, a, a * 100 + 91, zoe, "2.00").await;
    sqlx::query("UPDATE finance_invoices SET status='paid',amount_paid=total,amount_due=0 WHERE business_id=?")
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference,notes) VALUES(?,?,?,3.00,'USD','2026-12-01','cash','pos-register-old-1','Paid at the POS till')")
        .bind(a).bind(a).bind(a * 100 + 90).execute(&pool).await.unwrap();
    assert!(Store(pool.clone()).sync(a).await.unwrap());
    let posted_before: i64 = sqlx::query_scalar(
        "SELECT id FROM finance_payments WHERE business_id=? AND reference='pos-register-old-1'",
    )
    .bind(a)
    .fetch_one(&pool)
    .await
    .unwrap();
    let posted_lines = lines(&pool, a, "invoice_payment", posted_before).await;
    assert_eq!(posted_lines, pair("1000", "4000", "USD", "3.000"));
    sqlx::query("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference,notes) VALUES(?,?,?,2.00,'USD','2026-12-02','cash','pos-register-old-2','Paid at the POS till')")
        .bind(a).bind(a).bind(a * 100 + 91).execute(&pool).await.unwrap();

    invoice(&pool, a, a * 100 + 1, zoe, "8.00").await;
    let till = [
        (
            a,
            a * 100 + 1,
            hamra,
            "customer_deposit",
            "cash",
            "25.50",
            "USD",
            zoe,
        ),
        (
            a,
            a * 100 + 2,
            hamra,
            "customer_deposit",
            "card",
            "10.00",
            "USD",
            zoe,
        ),
        (
            a,
            a * 100 + 3,
            hamra,
            "customer_payment",
            "cash",
            "12.00",
            "USD",
            zoe,
        ),
        (
            a,
            a * 100 + 4,
            hamra,
            "customer_deposit",
            "cash",
            "45000000.00",
            "LBP",
            zoe,
        ),
        (
            a,
            a * 100 + 5,
            hamra,
            "customer_deposit",
            "whish",
            "1.235",
            "KWD",
            zoe,
        ),
        (
            b,
            b * 100 + 1,
            achrafieh,
            "customer_deposit",
            "cash",
            "7.00",
            "USD",
            sami,
        ),
    ];
    for (business, id, location, kind, method, amount, currency, customer) in till {
        entry(
            &pool, business, id, location, kind, method, amount, currency, customer,
        )
        .await;
    }
    let ledger = Ledger(pool.clone());
    for _ in 0..2 {
        for (business, id, ..) in till {
            ledger.apply_register_entry(business, id).await.unwrap();
        }
    }
    let facts = |b| {
        count(
            &pool,
            "SELECT COUNT(*) FROM pos_outbox WHERE business_id=? AND event_type='pos_store_credit_recorded'",
            b,
        )
    };
    assert_eq!(facts(a).await, 5);
    assert_eq!(facts(b).await, 1);

    relay_and_dispatch(&pool, &[a, b]).await;
    let store = Store(pool.clone());
    assert!(store.sync(a).await.unwrap());
    // A fact delivered again and a second visit post nothing more.
    let delivered = events(&pool, &[a, b], false).await;
    assert_eq!(delivered.len(), 6);
    dispatch(&pool, &delivered).await;
    assert!(!store.sync(a).await.unwrap());
    store.sync(b).await.unwrap();

    let drawer = format!("1050-{hamra}");
    let credit = |entry| credit_id(&pool, a, entry);
    assert_eq!(
        lines(&pool, a, "pos_store_credit", credit(a * 100 + 1).await).await,
        pair(&drawer, "2300", "USD", "25.500")
    );
    assert_eq!(
        lines(&pool, a, "pos_store_credit", credit(a * 100 + 2).await).await,
        pair("1010", "2300", "USD", "10.000")
    );
    assert_eq!(
        lines(&pool, a, "pos_store_credit", credit(a * 100 + 3).await).await,
        pair(&drawer, "2300", "USD", "4.000")
    );
    assert_eq!(
        lines(&pool, a, "pos_store_credit", credit(a * 100 + 4).await).await,
        pair(&drawer, "2300", "LBP", "45000000.000")
    );
    assert_eq!(
        lines(&pool, a, "pos_store_credit", credit(a * 100 + 5).await).await,
        pair("1010", "2300", "KWD", "1.235")
    );
    let tab: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT id,location_id FROM finance_payments WHERE business_id=? AND reference=?",
    )
    .bind(a)
    .bind(format!("pos-register-{}", a * 100 + 3))
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(tab.len(), 1);
    assert_eq!(tab[0].1, Some(hamra));
    assert_eq!(
        lines(&pool, a, "invoice_payment", tab[0].0).await,
        pair(&drawer, "4000", "USD", "8.000")
    );
    assert_eq!(
        lines(&pool, a, "invoice_payment", posted_before).await,
        posted_lines
    );
    let unposted_before: i64 = sqlx::query_scalar(
        "SELECT id FROM finance_payments WHERE business_id=? AND reference='pos-register-old-2'",
    )
    .bind(a)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        lines(&pool, a, "invoice_payment", unposted_before).await,
        pair("1000", "4000", "USD", "2.000")
    );
    assert_eq!(entries(&pool, a).await, 8);
    let names: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT code,name FROM finance_accounts WHERE business_id=? AND code IN (?,'2300') ORDER BY code",
    )
    .bind(a)
    .bind(&drawer)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        names,
        [
            (drawer.clone(), "Register drawer: Hamra".into()),
            ("2300".into(), "Customer deposits and credit".into())
        ]
    );
    let kinds: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT code,type FROM finance_accounts WHERE business_id=? AND code='2300'",
    )
    .bind(a)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kinds, [("2300".into(), "liability".into())]);

    assert_eq!(
        lines(
            &pool,
            b,
            "pos_store_credit",
            credit_id(&pool, b, b * 100 + 1).await
        )
        .await,
        pair(&format!("1050-{achrafieh}"), "2300", "USD", "7.000")
    );
    assert_eq!(entries(&pool, b).await, 1);
    assert_eq!(foreign_lines(&pool, &[a, b]).await, 0);
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT DATE_FORMAT(date,'%Y-%m-%d') FROM finance_journal_entries WHERE business_id=? AND source_type='pos_store_credit'",
    )
    .bind(a)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(days, ["2026-12-20"]);
    clean(&pool, &[a, b]).await;
}

/// Writes a store credit row the way a till writer does, fact included.
async fn credit_row(
    pool: &MySqlPool,
    b: i64,
    customer: i64,
    kind: &str,
    amount: &str,
    order: Option<i64>,
    reverses: Option<i64>,
    fact: bool,
) -> i64 {
    let mut tx = pool.begin().await.unwrap();
    let id = sqlx::query("INSERT INTO pos_store_credit_transactions(business_id,customer_id,order_id,type,currency,amount,balance_after,client_ref,reverses_id,location_id)
        VALUES(?,?,?,?,IF(?='refund_credit','KWD','USD'),?,0,CONCAT('test-',UUID()),?,?)")
        .bind(b).bind(customer).bind(order).bind(kind).bind(kind).bind(amount).bind(reverses).bind(b * 100 + 1)
        .execute(&mut *tx).await.unwrap().last_insert_id() as i64;
    if fact {
        record_fact(&mut tx, b, id).await.unwrap();
    }
    tx.commit().await.unwrap();
    id
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn spent_issued_refunded_and_reversed_credit_posts_each_once() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let c = 9_613_003_i64;
    let (location, customer) = (c * 100 + 1, 9_613_203_i64);
    clean(&pool, &[c]).await;
    register_on(&pool, &[c]).await;
    shop(&pool, c, location, "Gemmayze", customer).await;
    entry(
        &pool,
        c,
        c * 100 + 1,
        location,
        "customer_deposit",
        "cash",
        "20.00",
        "USD",
        customer,
    )
    .await;
    entry(
        &pool,
        c,
        c * 100 + 2,
        location,
        "customer_deposit",
        "cash",
        "5.00",
        "USD",
        customer,
    )
    .await;
    let ledger = Ledger(pool.clone());
    ledger.apply_register_entry(c, c * 100 + 1).await.unwrap();
    let deposit = credit_id(&pool, c, c * 100 + 1).await;
    let spent = credit_row(&pool, c, customer, "redeem", "-6.50", Some(77), None, true).await;
    let undo_deposit = credit_row(
        &pool,
        c,
        customer,
        "reversal",
        "-20.00",
        None,
        Some(deposit),
        true,
    )
    .await;
    let undo_spent = credit_row(
        &pool,
        c,
        customer,
        "reversal",
        "6.50",
        None,
        Some(spent),
        true,
    )
    .await;
    let issued = credit_row(&pool, c, customer, "issue", "3.00", None, None, true).await;
    let refunded = credit_row(
        &pool,
        c,
        customer,
        "refund_credit",
        "0.375",
        Some(78),
        None,
        true,
    )
    .await;
    // Spent on an invoice: its Finance invoice payment lowers 2300 instead.
    let on_invoice = credit_row(&pool, c, customer, "redeem", "-1.00", None, None, true).await;
    let undo_on_invoice = credit_row(
        &pool,
        c,
        customer,
        "reversal",
        "1.00",
        None,
        Some(on_invoice),
        true,
    )
    .await;
    // A deposit taken before this release has no fact, so its reversal posts nothing.
    let earlier = credit_row(&pool, c, customer, "deposit", "4.00", None, None, false).await;
    let undo_earlier = credit_row(
        &pool,
        c,
        customer,
        "reversal",
        "-4.00",
        None,
        Some(earlier),
        true,
    )
    .await;
    relay_and_dispatch(&pool, &[c]).await;

    // A reversal delivered before the deposit it undoes posts the deposit first.
    ledger.apply_register_entry(c, c * 100 + 2).await.unwrap();
    let late = credit_id(&pool, c, c * 100 + 2).await;
    let undo_late = credit_row(
        &pool,
        c,
        customer,
        "reversal",
        "-5.00",
        None,
        Some(late),
        true,
    )
    .await;
    relay(&pool, &[c]).await;
    let mut pending = events(&pool, &[c], true).await;
    assert_eq!(pending.len(), 2);
    pending.reverse();
    dispatch(&pool, &pending).await;
    let delivered = events(&pool, &[c], false).await;
    assert_eq!(delivered.len(), 11);
    dispatch(&pool, &delivered).await;

    let drawer = format!("1050-{location}");
    let posted = |id| lines(&pool, c, "pos_store_credit", id);
    assert_eq!(
        posted(deposit).await,
        pair(&drawer, "2300", "USD", "20.000")
    );
    assert_eq!(posted(spent).await, pair("2300", "4000", "USD", "6.500"));
    assert_eq!(
        posted(undo_deposit).await,
        pair("2300", &drawer, "USD", "20.000")
    );
    assert_eq!(
        posted(undo_spent).await,
        pair("4000", "2300", "USD", "6.500")
    );
    assert_eq!(posted(issued).await, pair("4000", "2300", "USD", "3.000"));
    assert_eq!(posted(refunded).await, pair("4000", "2300", "KWD", "0.375"));
    assert_eq!(posted(late).await, pair(&drawer, "2300", "USD", "5.000"));
    assert_eq!(
        posted(undo_late).await,
        pair("2300", &drawer, "USD", "5.000")
    );
    for nothing in [on_invoice, undo_on_invoice, earlier, undo_earlier] {
        assert!(posted(nothing).await.is_empty());
    }
    assert_eq!(entries(&pool, c).await, 8);
    assert_eq!(foreign_lines(&pool, &[c]).await, 0);
    clean(&pool, &[c]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_business_without_register_posting_keeps_cash_on_1000_and_records_no_fact() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let e = 9_613_005_i64;
    let (location, customer) = (e * 100 + 1, 9_613_205_i64);
    clean(&pool, &[e]).await;
    shop(&pool, e, location, "Byblos", customer).await;
    invoice(&pool, e, e * 100 + 1, customer, "4.00").await;
    entry(
        &pool,
        e,
        e * 100 + 1,
        location,
        "customer_deposit",
        "cash",
        "9.00",
        "USD",
        customer,
    )
    .await;
    entry(
        &pool,
        e,
        e * 100 + 2,
        location,
        "customer_payment",
        "cash",
        "4.00",
        "USD",
        customer,
    )
    .await;
    let ledger = Ledger(pool.clone());
    ledger.apply_register_entry(e, e * 100 + 1).await.unwrap();
    ledger.apply_register_entry(e, e * 100 + 2).await.unwrap();
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM pos_outbox WHERE business_id=?",
            e
        )
        .await,
        0
    );
    assert!(Store(pool.clone()).sync(e).await.unwrap());
    let (payment, location_id): (i64, Option<i64>) =
        sqlx::query_as("SELECT id,location_id FROM finance_payments WHERE business_id=?")
            .bind(e)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(location_id, None);
    assert_eq!(
        lines(&pool, e, "invoice_payment", payment).await,
        pair("1000", "4000", "USD", "4.000")
    );
    assert_eq!(entries(&pool, e).await, 1);
    clean(&pool, &[e]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_fact_an_older_worker_acknowledged_is_posted_once_by_the_replay() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let f = 9_613_006_i64;
    let (location, customer) = (f * 100 + 1, 9_613_206_i64);
    clean(&pool, &[f]).await;
    register_on(&pool, &[f]).await;
    shop(&pool, f, location, "Tyre", customer).await;
    entry(
        &pool,
        f,
        f * 100 + 1,
        location,
        "customer_deposit",
        "cash",
        "3.00",
        "USD",
        customer,
    )
    .await;
    Ledger(pool.clone())
        .apply_register_entry(f, f * 100 + 1)
        .await
        .unwrap();
    relay(&pool, &[f]).await;
    sqlx::query("UPDATE platform_events SET dispatched_at=NOW() WHERE business_id=?")
        .bind(f)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(entries(&pool, f).await, 0);
    let since = chrono::Utc::now().naive_utc() - chrono::Duration::hours(1);
    for _ in 0..2 {
        let outcome = replay_held_customer_money_facts(&pool, since).await;
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    }
    let deposit = credit_id(&pool, f, f * 100 + 1).await;
    assert_eq!(
        lines(&pool, f, "pos_store_credit", deposit).await,
        pair(&format!("1050-{location}"), "2300", "USD", "3.000")
    );
    assert_eq!(entries(&pool, f).await, 1);
    clean(&pool, &[f]).await;
}

async fn entries_for(pool: &MySqlPool, b: i64, transaction: i64) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM finance_journal_entries WHERE business_id=? AND source_type='pos_store_credit' AND source_id=?",
    )
    .bind(b)
    .bind(transaction)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn concurrent_deliveries_post_each_row_once() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let g = 9_613_007_i64;
    let (location, customer) = (g * 100 + 1, 9_613_207_i64);
    clean(&pool, &[g]).await;
    register_on(&pool, &[g]).await;
    shop(&pool, g, location, "Batroun", customer).await;
    let ledger = Ledger(pool.clone());
    for n in 1..=6 {
        entry(
            &pool,
            g,
            g * 100 + n,
            location,
            "customer_deposit",
            "cash",
            "2.00",
            "USD",
            customer,
        )
        .await;
        ledger.apply_register_entry(g, g * 100 + n).await.unwrap();
    }
    relay(&pool, &[g]).await;
    let deposits = events(&pool, &[g], true).await;
    assert_eq!(deposits.len(), 6);
    let subscriber = subscriber(&pool);
    // The same fact delivered twice at once.
    for event in &deposits[..3] {
        let (x, y) = tokio::join!(
            subscriber.dispatch_event(event),
            subscriber.dispatch_event(event)
        );
        x.unwrap();
        y.unwrap();
    }
    // A reversal delivered at the same moment as its unposted original.
    let mut reversals = Vec::new();
    for event in &deposits[3..] {
        let undo = credit_row(
            &pool,
            g,
            customer,
            "reversal",
            "-2.00",
            None,
            Some(event.subject_id),
            true,
        )
        .await;
        relay(&pool, &[g]).await;
        let reversal = events(&pool, &[g], true)
            .await
            .into_iter()
            .find(|pending| pending.subject_id == undo)
            .unwrap();
        let (x, y) = tokio::join!(
            subscriber.dispatch_event(event),
            subscriber.dispatch_event(&reversal)
        );
        x.unwrap();
        y.unwrap();
        reversals.push(undo);
    }
    let drawer = format!("1050-{location}");
    for event in &deposits {
        assert_eq!(entries_for(&pool, g, event.subject_id).await, 1);
        assert_eq!(
            lines(&pool, g, "pos_store_credit", event.subject_id).await,
            pair(&drawer, "2300", "USD", "2.000")
        );
    }
    for undo in reversals {
        assert_eq!(entries_for(&pool, g, undo).await, 1);
        assert_eq!(
            lines(&pool, g, "pos_store_credit", undo).await,
            pair("2300", &drawer, "USD", "2.000")
        );
    }
    assert_eq!(entries(&pool, g).await, 9);
    clean(&pool, &[g]).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_reversal_of_an_entry_voided_in_finance_retries_instead_of_skipping() {
    let _turn = SERIAL.lock().await;
    let pool = pool().await;
    let h = 9_613_008_i64;
    let (location, customer) = (h * 100 + 1, 9_613_208_i64);
    clean(&pool, &[h]).await;
    register_on(&pool, &[h]).await;
    shop(&pool, h, location, "Jounieh", customer).await;
    entry(
        &pool,
        h,
        h * 100 + 1,
        location,
        "customer_deposit",
        "cash",
        "6.00",
        "USD",
        customer,
    )
    .await;
    Ledger(pool.clone())
        .apply_register_entry(h, h * 100 + 1)
        .await
        .unwrap();
    relay_and_dispatch(&pool, &[h]).await;
    let deposit = credit_id(&pool, h, h * 100 + 1).await;
    sqlx::query("UPDATE finance_journal_entries SET status='void' WHERE business_id=? AND source_type='pos_store_credit' AND source_id=?")
        .bind(h)
        .bind(deposit)
        .execute(&pool)
        .await
        .unwrap();
    let undo = credit_row(
        &pool,
        h,
        customer,
        "reversal",
        "-6.00",
        None,
        Some(deposit),
        true,
    )
    .await;
    relay(&pool, &[h]).await;
    let pending = events(&pool, &[h], true).await;
    assert_eq!(pending.len(), 1);
    let failed = subscriber(&pool).dispatch_event(&pending[0]).await;
    assert!(failed.unwrap_err().contains("void"));
    assert_eq!(entries_for(&pool, h, undo).await, 0);
    clean(&pool, &[h]).await;
}
