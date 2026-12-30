use onion_finance_quotes::infrastructure::pos::payment::{apply, Payment};
use sqlx::MySqlPool;

// Payments of two businesses share an index gap while the table is near empty,
// where MySQL deadlocks one of them, so these tests take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_till_payment_settles_the_oldest_invoices_once() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = 9_602_001_i64;
    let clean = format!("DELETE FROM finance_payments WHERE business_id={b}; DELETE FROM finance_customer_payments WHERE business_id={b}; DELETE FROM finance_invoices WHERE business_id={b}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(id,owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency,paid_date) VALUES
        ({b}1,{b},{b},8,'1','A','sent','2026-01-01','2026-01-09',30,0,30,'USD',NULL),
        ({b}2,{b},{b},8,'2','A','partial','2026-01-01','2026-01-02',10,2.50,7.50,'USD','2025-12-01'),
        ({b}3,{b},{b},8,'3','A','overdue','2026-01-01','2026-01-05',5.25,0,5.25,'USD',NULL),
        ({b}4,{b},{b},8,'4','A','sent','2026-01-01','2026-01-01',9,0,9,'EUR',NULL),
        ({b}5,{b},{b},9,'5','B','sent','2026-01-01','2026-01-01',9,0,9,'USD',NULL),
        ({b}6,{b},{b},8,'6','A','sent','2026-01-01','2026-02-01',4,0,4,'USD',NULL)")))
        .execute(&pool).await?;
    let pay = |cents, reference| {
        apply(
            &pool,
            Payment {
                business: b,
                customer: 8,
                cents,
                currency: "USD",
                method: "card",
                reference,
                day: chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
                location: 0,
            },
        )
    };
    let state = || {
        sqlx::query_as::<_, (i64, String, String, String, Option<String>)>("SELECT id-?*10,status,CAST(amount_paid AS CHAR),CAST(amount_due AS CHAR),DATE_FORMAT(paid_date,'%Y-%m-%d') FROM finance_invoices WHERE business_id=? ORDER BY id")
            .bind(b).bind(b).fetch_all(&pool)
    };
    let row = |id, status: &str, paid: &str, due: &str, day: Option<&str>| {
        (
            id,
            status.into(),
            paid.into(),
            due.into(),
            day.map(Into::into),
        )
    };
    let (x, y) = tokio::join!(pay(2000, "till-1"), pay(2000, "till-1"));
    assert_eq!((x?, y?), (0, 0));
    let mut expected = vec![
        row(1, "partial", "7.25", "22.75", None),
        row(2, "paid", "10.00", "0.00", Some("2026-01-20")),
        row(3, "paid", "5.25", "0.00", Some("2026-01-20")),
        row(4, "sent", "0.00", "9.00", None),
        row(5, "sent", "0.00", "9.00", None),
        row(6, "sent", "0.00", "4.00", None),
    ];
    assert_eq!(state().await?, expected);
    assert_eq!(pay(3000, "till-2").await?, 325);
    expected[0] = row(1, "paid", "30.00", "0.00", Some("2026-01-20"));
    expected[5] = row(6, "paid", "4.00", "0.00", Some("2026-01-20"));
    assert_eq!(state().await?, expected);
    assert_eq!(pay(500, "till-3").await?, 500);
    let payments: Vec<(i64, String, String)> = sqlx::query_as("SELECT invoice_id-?*10,CAST(amount AS CHAR),reference FROM finance_payments WHERE business_id=? AND owner_id=? AND currency='USD' AND method='card' AND payment_date='2026-01-20' AND notes='Paid at the POS till' ORDER BY id")
        .bind(b).bind(b).bind(b).fetch_all(&pool).await?;
    let paid = |id, amount: &str, reference: &str| (id, amount.into(), reference.into());
    assert_eq!(
        payments,
        [
            paid(2, "7.50", "till-1"),
            paid(3, "5.25", "till-1"),
            paid(1, "7.25", "till-1"),
            paid(1, "22.75", "till-2"),
            paid(6, "4.00", "till-2"),
        ]
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_till_payment_settles_a_lira_tab_in_its_own_business() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (b, other) = (9_602_002_i64, 9_602_003_i64);
    let clean = [
        "finance_payments",
        "finance_customer_payments",
        "finance_invoices",
    ]
    .map(|t| format!("DELETE FROM {t} WHERE business_id IN ({b},{other})"))
    .join(";");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    // 120,000,000.00 overflowed decimal(10,2).
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES
        ({b},{b},8,'1','A','sent','2026-01-01','2026-01-09',120000000,0,120000000,'LBP'),
        ({other},{other},8,'1','A','sent','2026-01-01','2026-01-09',120000000,0,120000000,'LBP')")))
        .execute(&pool).await?;
    let pay = || {
        apply(
            &pool,
            Payment {
                business: b,
                customer: 8,
                cents: 15_000_000_000,
                currency: "LBP",
                method: "cash",
                reference: "till-lira",
                day: chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
                location: 0,
            },
        )
    };
    assert_eq!(pay().await?, 3_000_000_000);
    assert_eq!(pay().await?, 3_000_000_000);
    let invoices: Vec<(i64, String, String, String)> = sqlx::query_as("SELECT business_id,status,CAST(amount_paid AS CHAR),CAST(amount_due AS CHAR) FROM finance_invoices WHERE business_id IN (?,?) ORDER BY business_id")
        .bind(b).bind(other).fetch_all(&pool).await?;
    assert_eq!(
        invoices,
        [
            (b, "paid".into(), "120000000.00".into(), "0.00".into()),
            (other, "sent".into(), "0.00".into(), "120000000.00".into()),
        ]
    );
    let stored: (String, String) = sqlx::query_as("SELECT (SELECT CAST(SUM(amount) AS CHAR) FROM finance_payments WHERE business_id=?),(SELECT CAST(SUM(amount) AS CHAR) FROM finance_customer_payments WHERE business_id=?)")
        .bind(b).bind(b).fetch_one(&pool).await?;
    assert_eq!(stored, ("120000000.00".into(), "150000000.00".into()));
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_till_payment_passes_over_cancelled_and_void_invoices() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let b = 9_602_007_i64;
    let clean = format!("DELETE FROM finance_payments WHERE business_id={b}; DELETE FROM finance_customer_payments WHERE business_id={b}; DELETE FROM finance_invoices WHERE business_id={b}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES
        ({b},{b},8,'1','A','cancelled','2026-01-01','2026-01-02',30,0,30,'USD'),
        ({b},{b},8,'2','A','void','2026-01-01','2026-01-03',20,0,20,'USD'),
        ({b},{b},8,'3','A','sent','2026-01-01','2026-01-09',10,0,10,'USD')")))
        .execute(&pool).await?;
    let left = apply(
        &pool,
        Payment {
            business: b,
            customer: 8,
            cents: 1500,
            currency: "USD",
            method: "card",
            reference: "till-cancelled",
            day: chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
            location: 0,
        },
    )
    .await?;
    assert_eq!(left, 500);
    let invoices: Vec<(String, String, String)> = sqlx::query_as("SELECT status,CAST(amount_paid AS CHAR),CAST(amount_due AS CHAR) FROM finance_invoices WHERE business_id=? ORDER BY invoice_number")
        .bind(b).fetch_all(&pool).await?;
    assert_eq!(
        invoices,
        [
            ("cancelled".into(), "0.00".into(), "30.00".into()),
            ("void".into(), "0.00".into(), "20.00".into()),
            ("paid".into(), "10.00".into(), "0.00".into()),
        ]
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}

/// The payment tables as they will be once amounts keep three decimals.
async fn three_decimal_tables() -> sqlx::Result<MySqlPool> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPool::connect(&url).await?;
    sqlx::raw_sql(
        "DROP DATABASE IF EXISTS threedecimaltill; CREATE DATABASE threedecimaltill;
        CREATE TABLE threedecimaltill.finance_invoices LIKE finance_invoices;
        CREATE TABLE threedecimaltill.finance_payments LIKE finance_payments;
        CREATE TABLE threedecimaltill.finance_customer_payments LIKE finance_customer_payments;
        ALTER TABLE threedecimaltill.finance_invoices MODIFY total decimal(19,3), MODIFY amount_paid decimal(19,3), MODIFY amount_due decimal(19,3);
        ALTER TABLE threedecimaltill.finance_payments MODIFY amount decimal(19,3) NOT NULL;
        ALTER TABLE threedecimaltill.finance_customer_payments MODIFY amount decimal(19,3) NOT NULL",
    )
    .execute(&pool)
    .await?;
    let options: sqlx::mysql::MySqlConnectOptions = url.parse()?;
    MySqlPool::connect_with(options.database("threedecimaltill")).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_till_payment_reads_balances_kept_with_three_decimals() -> sqlx::Result<()> {
    let _turn = TURN.lock().await;
    let pool = three_decimal_tables().await?;
    sqlx::raw_sql("INSERT INTO finance_invoices(id,owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES
        (1,1,1,8,'1','A','sent','2026-01-01','2026-01-09',100,0,100,'KWD'),
        (2,2,2,8,'1','A','sent','2026-01-01','2026-01-09',1.235,0,1.235,'KWD')")
        .execute(&pool).await?;
    let pay = |business, cents, reference| {
        apply(
            &pool,
            Payment {
                business,
                customer: 8,
                cents,
                currency: "KWD",
                method: "card",
                reference,
                day: chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap(),
                location: 0,
            },
        )
    };
    assert_eq!(pay(1, 4_000, "a").await?, 0);
    assert_eq!(pay(1, 4_000, "a").await?, 0);
    assert_eq!(pay(1, 6_500, "b").await?, 500);
    assert_eq!(pay(1, 6_500, "b").await?, 500);
    // The till counts in hundredths, so a balance it cannot hold is refused
    // whole: rounding it would overpay the invoice or leave it open for ever.
    assert!(pay(2, 124, "c").await.is_err());
    let invoices: Vec<(String, String, String)> = sqlx::query_as("SELECT status,CAST(amount_paid AS CHAR),CAST(amount_due AS CHAR) FROM finance_invoices ORDER BY id")
        .fetch_all(&pool).await?;
    assert_eq!(
        invoices,
        [
            ("paid".into(), "100.000".into(), "0.000".into()),
            ("sent".into(), "0.000".into(), "1.235".into()),
        ]
    );
    let recorded: i64 = sqlx::query_scalar("SELECT (SELECT COUNT(*) FROM finance_payments WHERE business_id=2)+(SELECT COUNT(*) FROM finance_customer_payments WHERE business_id=2)")
        .fetch_one(&pool).await?;
    assert_eq!(recorded, 0);
    sqlx::raw_sql("DROP DATABASE threedecimaltill")
        .execute(&pool)
        .await?;
    Ok(())
}
