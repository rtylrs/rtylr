use onion_erp_stock_transfers::infrastructure::pos::{apply, apply_payload};
use sqlx::{MySql, MySqlPool, Transaction};

static FIXTURE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
const MILK: &str = r#"{"items":[{"product_id":23,"quantity":1}]}"#;
const SALE: &str = r#"{"items":[{"product_id":21,"quantity":1.25}]}"#;
const OTHER: &str = r#"{"items":[{"product_id":22,"quantity":2}]}"#;

async fn fixture(pool: &MySqlPool) -> sqlx::Result<Transaction<'static, MySql>> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,track_inventory) VALUES
            (21,1,1,'Latte',1),(22,2,2,'Tea',1),(23,1,1,'Milk',0);
         INSERT INTO erp_recipes(id,business_id,product_id,version,created_by) VALUES(31,1,21,1,1);
         INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position)
            VALUES(1,31,23,0.2,0);",
    )
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}

async fn movements(tx: &mut Transaction<'_, MySql>) -> sqlx::Result<Vec<(i64, i64, i64, i64)>> {
    sqlx::query_as(
        "SELECT business_id,reference_id,product_id,CAST(quantity_change*1000 AS SIGNED)
        FROM stock_ledger WHERE business_id IN (1,2) AND reference_type='pos_order'
        AND reference_id BETWEEN 41 AND 45 ORDER BY id LIMIT 10",
    )
    .fetch_all(&mut **tx)
    .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn zero_movements_survive_replay_and_refund() -> sqlx::Result<()> {
    let _guard = FIXTURE.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = fixture(&pool).await?;
    let sale = serde_json::from_str(SALE).unwrap();
    apply(&mut tx, 1, 41, sale, false).await?;
    apply_payload(&mut tx, 1, 42, "{}", false).await?;
    apply_payload(&mut tx, 1, 43, MILK, false).await?;
    apply_payload(&mut tx, 2, 41, OTHER, false).await?;
    sqlx::raw_sql(
        "UPDATE erp_products SET track_inventory=1 WHERE business_id=1 AND id=23;
       INSERT INTO erp_recipes(business_id,product_id,version,created_by) VALUES(1,21,2,1);",
    )
    .execute(&mut *tx)
    .await?;
    for refund in [false, true, true] {
        apply_payload(&mut tx, 1, 41, SALE, refund).await?;
        apply_payload(&mut tx, 1, 42, SALE, refund).await?;
        apply_payload(&mut tx, 1, 43, MILK, refund).await?;
        apply_payload(&mut tx, 2, 41, OTHER, refund).await?;
    }
    assert_eq!(
        movements(&mut tx).await?,
        vec![(2, 41, 22, -2000), (2, 41, 22, 2000)]
    );
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn refunds_wait_for_pending_sales_and_preserve_legacy_returns() -> sqlx::Result<()> {
    let _guard = FIXTURE.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = fixture(&pool).await?;
    sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,dedupe_key,payload,occurred_at)
        VALUES(2,'pos_order_paid','pos_order',43,'pos_order_paid:pos_order:43',?,NOW())")
        .bind(OTHER).execute(&mut *tx).await?;
    assert!(matches!(
        apply_payload(&mut tx, 2, 43, OTHER, true).await,
        Err(sqlx::Error::Protocol(_))
    ));
    sqlx::raw_sql("INSERT INTO platform_events(business_id,event_type,subject_type,subject_id,dedupe_key,payload)
        SELECT business_id,event_type,subject_type,subject_id,CONCAT('pos:',dedupe_key),payload
        FROM pos_outbox WHERE business_id=2 AND subject_id=43;
        UPDATE pos_outbox SET relayed_at=NOW() WHERE business_id=2 AND subject_id=43;")
        .execute(&mut *tx).await?;
    assert!(matches!(
        apply_payload(&mut tx, 2, 43, OTHER, true).await,
        Err(sqlx::Error::Protocol(_))
    ));
    assert!(movements(&mut tx).await?.is_empty());
    apply_payload(&mut tx, 2, 43, OTHER, false).await?;
    apply_payload(&mut tx, 2, 43, "{}", true).await?;
    sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,dedupe_key,payload,occurred_at)
        VALUES(1,'pos_order_paid','pos_order',44,'pos_order_paid:pos_order:44',?,NOW())")
        .bind(SALE).execute(&mut *tx).await?;
    for _ in 0..2 {
        apply_payload(&mut tx, 2, 44, OTHER, true).await?;
    }
    assert_eq!(
        movements(&mut tx).await?,
        vec![(2, 43, 22, -2000), (2, 43, 22, 2000), (2, 44, 22, 2000)]
    );
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn concurrent_delivery_waits_for_commit_and_retries_after_rollback() -> sqlx::Result<()> {
    let _guard = FIXTURE.lock().await;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut first = pool.begin().await?;
    let order: i64 = sqlx::query_scalar("SELECT CAST(UUID_SHORT() AS SIGNED)")
        .fetch_one(&mut *first)
        .await?;
    apply_payload(&mut first, 2, order, "{}", false).await?;
    let mut second = fixture(&pool).await?;
    let retry = async {
        apply_payload(&mut second, 2, order, OTHER, false).await?;
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM stock_ledger WHERE business_id=2 AND reference_type='pos_order' AND reference_id=?")
            .bind(order).fetch_one(&mut *second).await?;
        second.rollback().await?;
        Ok::<_, sqlx::Error>(count)
    };
    tokio::pin!(retry);
    let blocked = tokio::time::timeout(std::time::Duration::from_millis(50), &mut retry).await;
    first.commit().await?;
    let waited_for_commit = blocked.is_err();
    let count = match blocked {
        Ok(result) => result,
        Err(_) => retry.await,
    };
    sqlx::query("DELETE FROM stock_pos_sales WHERE business_id=2 AND order_id=?")
        .bind(order)
        .execute(&pool)
        .await?;
    assert_eq!(count?, 0);
    assert!(waited_for_commit);

    let mut failed = fixture(&pool).await?;
    apply_payload(&mut failed, 2, 45, OTHER, false).await?;
    failed.rollback().await?;
    let mut retried = fixture(&pool).await?;
    apply_payload(&mut retried, 2, 45, OTHER, false).await?;
    assert_eq!(movements(&mut retried).await?, vec![(2, 45, 22, -2000)]);
    retried.rollback().await
}
