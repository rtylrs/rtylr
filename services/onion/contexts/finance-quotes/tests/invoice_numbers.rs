use onion_finance_quotes::infrastructure::allocate_invoice_number;
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

// Each test owns its businesses, so the tests can run side by side.
const CAFE: i64 = 9_603_011;
const BAKERY: i64 = 9_603_012;
const KIOSK: i64 = 9_603_013;
const SHOP: i64 = 9_603_021;
const OTHER_SHOP: i64 = 9_603_022;
const RUSH: [i64; 3] = [9_603_031, 9_603_032, 9_603_033];

async fn clean(pool: &MySqlPool, businesses: &[i64]) -> sqlx::Result<()> {
    for table in [
        "finance_invoices",
        "finance_invoice_sequences",
        "finance_settings",
    ] {
        for business in businesses {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE business_id = ?"
            )))
            .bind(business)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

async fn set_prefix(pool: &MySqlPool, business: i64, prefix: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO finance_settings (business_id, invoice_prefix, updated_by) VALUES (?, ?, 1) \
         ON DUPLICATE KEY UPDATE invoice_prefix = VALUES(invoice_prefix)",
    )
    .bind(business)
    .bind(prefix)
    .execute(pool)
    .await?;
    Ok(())
}

async fn keep(pool: &MySqlPool, business: i64, number: &str) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, issue_date, due_date, total) \
         VALUES (1, ?, ?, '[test] Customer', '2026-12-23', '2027-01-22', 1)",
    )
    .bind(business)
    .bind(number)
    .execute(pool)
    .await?;
    Ok(())
}

/// Numbers and saves one invoice the way every creator does: in one transaction.
async fn create(pool: &MySqlPool, business: i64) -> sqlx::Result<String> {
    let mut tx = pool.begin().await?;
    let number = allocate_invoice_number(&mut tx, business, 2026)
        .await
        .map_err(|e| sqlx::Error::Protocol(format!("{e:?}")))?;
    sqlx::query(
        "INSERT INTO finance_invoices (owner_id, business_id, invoice_number, client_name, issue_date, due_date, total) \
         VALUES (1, ?, ?, '[test] Customer', '2026-12-23', '2027-01-22', 1)",
    )
    .bind(business)
    .bind(&number)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(number)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn invoice_numbers_follow_each_business_prefix() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    clean(&pool, &[CAFE, BAKERY, KIOSK]).await?;
    set_prefix(&pool, CAFE, "TS").await?;
    set_prefix(&pool, BAKERY, "BK/").await?;

    assert_eq!(create(&pool, CAFE).await?, "TS-2026-0001");
    assert_eq!(create(&pool, BAKERY).await?, "BK/-2026-0001");
    assert_eq!(create(&pool, CAFE).await?, "TS-2026-0002");
    // No saved settings: the number keeps the INV start it always had.
    assert_eq!(create(&pool, KIOSK).await?, "INV-2026-0001");
    assert_eq!(create(&pool, BAKERY).await?, "BK/-2026-0002");
    assert_eq!(create(&pool, KIOSK).await?, "INV-2026-0002");

    clean(&pool, &[CAFE, BAKERY, KIOSK]).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_prefix_change_mid_year_starts_its_own_count_and_never_reuses_a_number(
) -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    clean(&pool, &[SHOP, OTHER_SHOP]).await?;
    // Numbers saved before the counter existed still move it forward.
    keep(&pool, SHOP, "INV-2026-0007").await?;
    assert_eq!(create(&pool, SHOP).await?, "INV-2026-0008");

    set_prefix(&pool, SHOP, "TS").await?;
    assert_eq!(create(&pool, SHOP).await?, "TS-2026-0001");
    // Letter case never makes a second count: numbers are unique without it.
    set_prefix(&pool, SHOP, "ts").await?;
    assert_eq!(create(&pool, SHOP).await?, "ts-2026-0002");

    // A prefix that holds a year and a dash does not move the INV count.
    set_prefix(&pool, SHOP, "INV-2026").await?;
    assert_eq!(create(&pool, SHOP).await?, "INV-2026-2026-0001");
    // An underscore is a character here, not a pattern that matches others.
    keep(&pool, SHOP, "AXB-2026-0040").await?;
    set_prefix(&pool, SHOP, "A_B").await?;
    assert_eq!(create(&pool, SHOP).await?, "A_B-2026-0001");

    set_prefix(&pool, SHOP, "INV").await?;
    assert_eq!(create(&pool, SHOP).await?, "INV-2026-0009");
    set_prefix(&pool, SHOP, "TS").await?;
    assert_eq!(create(&pool, SHOP).await?, "TS-2026-0003");

    // Another business with the same prefix keeps a count of its own.
    set_prefix(&pool, OTHER_SHOP, "TS").await?;
    assert_eq!(create(&pool, OTHER_SHOP).await?, "TS-2026-0001");

    clean(&pool, &[SHOP, OTHER_SHOP]).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn concurrent_creates_get_distinct_gap_free_numbers() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(12)
        .connect(&url)
        .await?;
    clean(&pool, &RUSH).await?;
    set_prefix(&pool, RUSH[0], "TS").await?;
    // Two counters already exist; the kiosk's first number is part of the race.
    assert_eq!(create(&pool, RUSH[0]).await?, "TS-2026-0001");
    assert_eq!(create(&pool, RUSH[1]).await?, "INV-2026-0001");

    let mut tasks = Vec::new();
    for n in 0..20 {
        let pool = pool.clone();
        let business = match n % 4 {
            0 => RUSH[1],
            1 => RUSH[2],
            _ => RUSH[0],
        };
        tasks.push(tokio::spawn(async move {
            (business, create(&pool, business).await)
        }));
    }
    let mut cafe = vec!["TS-2026-0001".to_string()];
    let mut bakery = vec!["INV-2026-0001".to_string()];
    let mut kiosk = Vec::new();
    for task in tasks {
        let (business, number) = task.await.expect("task finished");
        match business {
            b if b == RUSH[0] => cafe.push(number?),
            b if b == RUSH[1] => bakery.push(number?),
            _ => kiosk.push(number?),
        }
    }
    for numbers in [&mut cafe, &mut bakery, &mut kiosk] {
        numbers.sort();
    }
    let expected = |prefix: &str, count: usize| -> Vec<String> {
        (1..=count)
            .map(|n| format!("{prefix}-2026-{n:04}"))
            .collect()
    };
    assert_eq!(cafe, expected("TS", 11));
    assert_eq!(bakery, expected("INV", 6));
    assert_eq!(kiosk, expected("INV", 5));

    clean(&pool, &RUSH).await
}
