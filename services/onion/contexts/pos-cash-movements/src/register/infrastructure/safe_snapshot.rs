use super::*;
use sqlx::mysql::MySqlPoolOptions;

pub(in crate::register) async fn check_concurrent_transfer() -> sqlx::Result<()> {
    let admin = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let id: u64 = sqlx::query_scalar("SELECT UUID_SHORT()")
        .fetch_one(&admin)
        .await?;
    let schema = format!("safe_test_{id}");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {schema}")))
        .execute(&admin)
        .await?;
    let result = tokio::spawn(read_during_transfer(admin.clone(), schema.clone())).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {schema}")))
        .execute(&admin)
        .await?;
    result.unwrap()
}

async fn read_during_transfer(admin: MySqlPool, schema: String) -> sqlx::Result<()> {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE TABLE {schema}.pos_cash_movements LIKE pos_cash_movements"
    )))
    .execute(&admin)
    .await?;
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET SESSION TRANSACTION ISOLATION LEVEL READ COMMITTED")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect_with(admin.connect_options().as_ref().clone().database(&schema))
        .await?;
    let mut writer = pool.acquire().await?;
    sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id)
        WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<51)
        SELECT 1,2,5,7,'drop',10,CASE WHEN n=1 THEN 'AED' WHEN n=51 THEN 'USD'
             ELSE CONCAT('B',LPAD(n,2,'0')) END,'drawer',5,'safe',2 FROM seq")
        .execute(&mut *writer).await?;
    let mut connection = SafeConnection::prepare(&pool).await?;
    let mut tx = connection.begin().await?;
    let mut rows = Vec::new();
    assert!(read_balance_page(&mut tx, 1, 2, &mut rows).await?);
    assert_eq!(rows.len(), 50);
    assert_eq!(rows[0], ("AED".into(), CurrencyAmount(10000)));

    sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,session_id,employee_id,type,amount,currency,from_place,from_place_id,to_place,to_place_id)
        VALUES (1,2,5,7,'cash_in',2,'AED','safe',2,'drawer',5),
               (1,2,5,7,'drop',3,'USD','drawer',5,'safe',2)")
        .execute(&mut *writer).await?;
    assert!(!read_balance_page(&mut tx, 1, 2, &mut rows).await?);
    tx.commit().await?;
    drop(connection);
    assert_eq!(rows.len(), 51);
    assert_eq!(rows[50], ("USD".into(), CurrencyAmount(10000)));
    let fresh = balances(&pool, 1, 2).await?;
    assert_eq!(fresh[0].1, CurrencyAmount(8000));
    assert_eq!(fresh[50].1, CurrencyAmount(13000));
    Ok(())
}

pub(in crate::register) async fn check_cancelled_setup() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    let id = || sqlx::query_scalar::<_, u64>("SELECT CONNECTION_ID()").fetch_one(&pool);
    let first = id().await?;
    let pending = SafeConnection::prepare(&pool).await?;
    drop(pending);
    let next = id().await?;
    assert_ne!(first, next);
    let mut reader = SafeConnection::prepare(&pool).await?;
    reader.begin().await?.commit().await?;
    drop(reader);
    assert_eq!(id().await?, next);
    Ok(())
}
