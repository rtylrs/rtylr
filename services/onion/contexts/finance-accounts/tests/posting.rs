use onion_finance_accounts::infrastructure::Store;
use sqlx::{Connection, MySqlConnection, MySqlPool};
use std::time::Duration;

async fn pool() -> MySqlPool {
    MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap()
}
async fn clean(pool: &MySqlPool, b: i64) {
    for sql in [
        "DELETE l FROM finance_journal_lines l JOIN finance_journal_entries e ON e.id=l.entry_id WHERE e.business_id=?",
        "DELETE FROM finance_journal_entries WHERE business_id=?",
        "DELETE FROM finance_accounts WHERE business_id=?",
        "DELETE FROM finance_expenses WHERE business_id=?",
        "DELETE FROM finance_payments WHERE business_id=?",
        "DELETE FROM finance_invoices WHERE business_id=?",
        "DELETE FROM finance_bank_feeds WHERE business_id=?",
        "DELETE FROM finance_bank_accounts WHERE business_id=?",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).bind(b).execute(pool).await.unwrap();
    }
}
/// 450 approved expenses and 90 payments that post, in shuffled dates, plus
/// rows that never do.
async fn seed(pool: &MySqlPool, b: i64) {
    let numbers = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<450)";
    for sql in [
        format!("INSERT INTO finance_expenses(owner_id,business_id,description,amount,currency,expense_date,payment_method,status) {numbers} SELECT {b}+i%3,{b},CONCAT('Item ',i),i*1.125,ELT(1+i%3,'USD','KWD',''),DATE_ADD('2026-01-01',INTERVAL (i*37)%60 DAY),ELT(1+i%4,'cash','card',NULL,'other'),'approved' FROM n"),
        format!("INSERT INTO finance_expenses(owner_id,business_id,description,amount,expense_date,status,source_type,source_id) VALUES ({b},{b},'Pending',5,'2026-01-01','pending',NULL,NULL),({b},{b},'Register',5,'2026-01-01','approved','pos_register_entry',1),({b},{b},'Zero',0,'2026-01-01','approved',NULL,NULL),({b},{b},'Refund',-5,'2026-01-01','approved',NULL,NULL)"),
        format!("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,issue_date,due_date) VALUES({b},{b},{b},'T-{b}','Zoë','2026-01-01','2026-01-02')"),
        format!("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference) {numbers} SELECT {b},{b},{b},i*0.37,ELT(1+i%2,'USD','EUR'),DATE_ADD('2026-01-01',INTERVAL (i*7)%30 DAY),ELT(1+i%3,'cash','card','whish'),CONCAT('r',i) FROM n WHERE i<=90"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql.as_str())).execute(pool).await.unwrap();
    }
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
/// Every entry has exactly the lines, accounts and text its source calls for.
async fn assert_exact(pool: &MySqlPool, b: i64) {
    let wrong = count(
        pool,
        "SELECT COUNT(*) FROM (
            SELECT 'expense' kind,id,owner_id,expense_date day,CONCAT('Expense: ',description) text,amount,COALESCE(NULLIF(currency,''),'USD') currency,
                '6000' debit,IF(COALESCE(payment_method,'cash')='cash','1000','1010') credit,business_id FROM finance_expenses
            UNION ALL SELECT 'invoice_payment',p.id,p.owner_id,p.payment_date,CONCAT('Payment for ',i.invoice_number,' · ',i.client_name),p.amount,p.currency,
                IF(p.method='cash','1000','1010'),'4000',p.business_id FROM finance_payments p JOIN finance_invoices i ON i.id=p.invoice_id
        ) s RIGHT JOIN finance_journal_entries e ON e.source_type=s.kind AND e.source_id=s.id AND e.business_id=s.business_id
        WHERE e.business_id=? AND NOT (e.status='posted' AND e.posted_at IS NOT NULL AND e.owner_id=s.owner_id AND e.date=s.day AND BINARY e.description=BINARY s.text
            AND (SELECT GROUP_CONCAT(CONCAT_WS(' ',a.code,a.currency,a.business_id,l.debit,l.credit) ORDER BY l.id) FROM finance_journal_lines l JOIN finance_accounts a ON a.id=l.account_id WHERE l.entry_id=e.id)
                <=> CONCAT(CONCAT_WS(' ',s.debit,s.currency,e.business_id,CAST(s.amount AS DECIMAL(18,3)),'0.000'),',',CONCAT_WS(' ',s.credit,s.currency,e.business_id,'0.000',CAST(s.amount AS DECIMAL(18,3)))) IS TRUE)",
        b,
    )
    .await;
    assert_eq!(wrong, 0);
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn simultaneous_first_visits_post_everything_once() {
    let (b, pool) = (9_601_001, pool().await);
    clean(&pool, b).await;
    seed(&pool, b).await;
    let visit = || async { Store(crate::pool().await).sync(b).await.unwrap() };
    let visits = tokio::join!(visit(), visit(), visit(), visit());
    assert!(visits.0 || visits.1 || visits.2 || visits.3);
    assert_eq!(entries(&pool, b).await, 540);
    assert_exact(&pool, b).await;
    // Four accounts in each of the three currencies.
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM finance_accounts WHERE business_id=?",
            b
        )
        .await,
        12
    );
    assert!(!Store(pool.clone()).sync(b).await.unwrap());
    assert_eq!(entries(&pool, b).await, 540);
    clean(&pool, b).await;
}

/// Holds the journal key of the last expense to be posted, so a visit posts
/// its first batches and then waits.
async fn hold_last(pool: &MySqlPool, b: i64) -> (MySqlConnection, i64) {
    let last: i64 = sqlx::query_scalar("SELECT id FROM finance_expenses WHERE business_id=? AND status='approved' AND amount>0 AND source_type IS NULL ORDER BY expense_date DESC,id DESC LIMIT 1")
        .bind(b)
        .fetch_one(pool)
        .await
        .unwrap();
    let mut other = MySqlConnection::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("BEGIN; INSERT INTO finance_journal_entries(owner_id,business_id,date,description,status,source_type,source_id) VALUES({b},{b},'2026-01-01','Other visit','posted','expense',{last})")))
        .execute(&mut other)
        .await
        .unwrap();
    (other, last)
}
async fn wait_for_entries(pool: &MySqlPool, b: i64, expected: i64) {
    for _ in 0..200 {
        if entries(pool, b).await == expected {
            // Long enough for the next batch to reach the held key.
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(entries(pool, b).await, expected);
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "expected {expected} entries, got {}",
        entries(pool, b).await
    );
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_interrupted_visit_leaves_whole_entries_and_the_next_one_finishes() {
    let (b, pool) = (9_601_002, pool().await);
    clean(&pool, b).await;
    seed(&pool, b).await;
    let (mut other, _) = hold_last(&pool, b).await;
    let store = Store(crate::pool().await);
    let visit = tokio::spawn(async move { store.sync(b).await });
    wait_for_entries(&pool, b, 400).await;
    // The Register keeps posting to the same ledger while the batch waits.
    let register = sqlx::query("INSERT INTO finance_journal_entries(owner_id,business_id,date,description,status,source_type,source_id) VALUES(?,?,'2026-01-01','Register','posted','pos_register_entry',7)")
        .bind(b).bind(b).execute(&pool);
    let register = tokio::time::timeout(Duration::from_secs(5), register)
        .await
        .expect("posting blocks the Register")
        .unwrap()
        .last_insert_id();
    sqlx::query("DELETE FROM finance_journal_entries WHERE id=?")
        .bind(register)
        .execute(&pool)
        .await
        .unwrap();
    visit.abort();
    assert!(visit.await.unwrap_err().is_cancelled());
    sqlx::query("ROLLBACK").execute(&mut other).await.unwrap();
    assert_eq!(entries(&pool, b).await, 400);
    assert_exact(&pool, b).await;
    assert!(Store(pool.clone()).sync(b).await.unwrap());
    assert_eq!(entries(&pool, b).await, 540);
    assert_exact(&pool, b).await;
    clean(&pool, b).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_entry_posted_meanwhile_is_skipped_and_the_rest_still_post() {
    let (b, pool) = (9_601_003, pool().await);
    clean(&pool, b).await;
    seed(&pool, b).await;
    let (mut other, last) = hold_last(&pool, b).await;
    let store = Store(crate::pool().await);
    let visit = tokio::spawn(async move { store.sync(b).await });
    wait_for_entries(&pool, b, 400).await;
    sqlx::query("COMMIT").execute(&mut other).await.unwrap();
    assert!(visit.await.unwrap().unwrap());
    assert_eq!(entries(&pool, b).await, 540);
    let kept: String = sqlx::query_scalar("SELECT description FROM finance_journal_entries WHERE business_id=? AND source_type='expense' AND source_id=?")
        .bind(b).bind(last).fetch_one(&pool).await.unwrap();
    assert_eq!(kept, "Other visit");
    sqlx::query("DELETE FROM finance_journal_entries WHERE business_id=? AND source_type='expense' AND source_id=?")
        .bind(b).bind(last).execute(&pool).await.unwrap();
    assert_exact(&pool, b).await;
    clean(&pool, b).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_row_that_cannot_post_stops_only_what_comes_after_it() {
    let (b, pool) = (9_601_004, pool().await);
    clean(&pool, b).await;
    seed(&pool, b).await;
    // MySQL rejects this date when it is posted, inside a batch with valid expenses before it.
    let mut conn = pool.acquire().await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("SET @mode=@@sql_mode,sql_mode=''; INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,payment_date,method) VALUES({b},{b},{b},1,'0000-00-00','cash'); SET sql_mode=@mode")))
        .execute(&mut *conn).await.unwrap();
    drop(conn);
    let store = Store(pool.clone());
    assert!(store.sync(b).await.is_err());
    assert_eq!(entries(&pool, b).await, 450);
    assert_exact(&pool, b).await;
    sqlx::query("DELETE FROM finance_payments WHERE business_id=? AND reference IS NULL")
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    // This amount is too large to read, so it fails before its batch is sent.
    sqlx::query("INSERT INTO finance_expenses(id,owner_id,business_id,description,amount,expense_date,status) VALUES(?,?,?,'Huge',9999999999999999,'2027-01-01','approved')")
        .bind(b).bind(b).bind(b).execute(&pool).await.unwrap();
    sqlx::query("DELETE e,l FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id=e.id WHERE e.business_id=? AND e.date>='2026-02-01'")
        .bind(b).execute(&pool).await.unwrap();
    assert!(entries(&pool, b).await < 450);
    assert!(store.sync(b).await.is_err());
    assert_eq!(entries(&pool, b).await, 450);
    assert_exact(&pool, b).await;
    clean(&pool, b).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn bank_import_adds_only_new_feeds_to_each_connected_account() {
    let (b, pool) = (9_601_005, pool().await);
    clean(&pool, b).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_bank_accounts(id,owner_id,business_id,name,balance,is_connected,last_synced_at) VALUES
        ({b}1,{b},{b},'New',10.10,TRUE,NULL),({b}2,{b},{b},'Synced',20,TRUE,'2026-01-05'),({b}3,{b},{b},'Quiet',NULL,TRUE,'2026-01-05'),({b}4,{b},{b},'Off',40,FALSE,NULL);
        INSERT INTO finance_bank_feeds(owner_id,business_id,bank_account_id,amount_minor_units,occurred_at,external_id,created_at) VALUES
        ({b},{b},{b}1,-230,'2026-01-03','a','2026-01-03'),({b},{b},{b}1,101,'2026-01-03','b','2026-01-06'),
        ({b},{b},{b}2,500,'2026-01-03','c','2026-01-05'),({b},{b},{b}2,725,'2026-01-03','d','2026-01-06'),
        ({b},{b},{b}4,999,'2026-01-03','e','2026-01-06'),({b},{b}+1,{b}1,999,'2026-01-03','f','2026-01-06')")))
        .execute(&pool).await.unwrap();
    let (one, two) = (Store(pool.clone()), Store(pool.clone()));
    let (x, y) = tokio::join!(one.import(b), two.import(b));
    assert_eq!(x.unwrap() + y.unwrap(), 3);
    let rows: Vec<(String, String, bool)> = sqlx::query_as("SELECT name,CAST(COALESCE(balance,-1) AS CHAR),last_synced_at>'2026-02-01' IS TRUE FROM finance_bank_accounts WHERE business_id=? ORDER BY id")
        .bind(b).fetch_all(&pool).await.unwrap();
    let row = |name: &str, balance: &str, synced| (name.into(), balance.into(), synced);
    assert_eq!(
        rows,
        [
            row("New", "8.81", true),
            row("Synced", "27.25", true),
            row("Quiet", "0.00", true),
            row("Off", "40.00", false)
        ]
    );
    sqlx::query("DELETE FROM finance_bank_feeds WHERE owner_id=?")
        .bind(b)
        .execute(&pool)
        .await
        .unwrap();
    clean(&pool, b).await;
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn payments_kept_with_three_decimals_post_exactly() {
    let b = 9_601_006;
    let mut create = String::from(
        "DROP DATABASE IF EXISTS threedecimaljournal; CREATE DATABASE threedecimaljournal;",
    );
    for table in [
        "finance_invoices",
        "finance_payments",
        "finance_expenses",
        "finance_accounts",
        "finance_journal_entries",
        "finance_journal_lines",
    ] {
        create += &format!("CREATE TABLE threedecimaljournal.{table} LIKE {table};");
    }
    create +=
        "ALTER TABLE threedecimaljournal.finance_payments MODIFY amount decimal(19,3) NOT NULL";
    sqlx::raw_sql(sqlx::AssertSqlSafe(create))
        .execute(&pool().await)
        .await
        .unwrap();
    let options: sqlx::mysql::MySqlConnectOptions = std::env::var("ONION_TEST_DATABASE_URL")
        .unwrap()
        .parse()
        .unwrap();
    let pool = MySqlPool::connect_with(options.database("threedecimaljournal"))
        .await
        .unwrap();
    seed(&pool, b).await;
    sqlx::query("INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference) VALUES (?,?,?,1.235,'KWD','2026-01-03','card','fils')")
        .bind(b).bind(b).bind(b).execute(&pool).await.unwrap();
    assert!(Store(pool.clone()).sync(b).await.unwrap());
    assert_eq!(entries(&pool, b).await, 541);
    assert_exact(&pool, b).await;
    sqlx::raw_sql("DROP DATABASE threedecimaljournal")
        .execute(&pool)
        .await
        .unwrap();
}
