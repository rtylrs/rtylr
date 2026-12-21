use onion_erp_stock_transfers::infrastructure::pos::apply_payload;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn paid_sale_and_refund_skip_missing_recipe_ingredients() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "INSERT INTO pos_locations(id,owner_id,business_id,name) VALUES (8,1,1,'Cafe');
         INSERT INTO erp_products(id,owner_id,business_id,name,track_inventory) VALUES
            (10,1,1,'Latte',1),(11,1,1,'Milk',1),(12,2,2,'Cocoa',1),
            (13,1,1,'Tonic',1),(14,1,1,'Cup',NULL),(15,1,1,'Tea',1);
         INSERT INTO erp_recipes(id,business_id,product_id,version,created_by) VALUES
            (20,1,10,1,1),(21,1,10,2,1),(22,1,13,1,1),(23,2,10,3,2),
            (24,1,15,1,1),(25,1,15,2,1);
         INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position) VALUES
            (1,20,11,9,0),(1,21,12,1,0),(1,21,99,1,1),(1,21,11,0.251,2),
            (1,21,14,1,3),(1,22,99,1,0),(2,23,12,1,0),(1,24,11,1,0);",
    ).execute(&mut *tx).await?;

    let tonic = r#"{"branch_id":8,"items":[{"product_id":13,"quantity":1}]}"#;
    apply_payload(&mut tx, 1, 43, tonic, false).await?;
    let sale = r#"{"branch_id":8,"items":[{"product_id":10,"quantity":1.5},{"product_id":13,"quantity":1},{"product_id":15,"quantity":2}]}"#;
    apply_payload(&mut tx, 1, 42, sale, false).await?;
    sqlx::query(
        "INSERT INTO erp_recipes(business_id,product_id,version,created_by) VALUES(1,10,3,1),(1,13,2,1)",
    )
    .execute(&mut *tx)
    .await?;
    apply_payload(&mut tx, 1, 42, sale, false).await?;

    for refund in [false, true, true] {
        apply_payload(&mut tx, 1, 43, tonic, refund).await?;
    }
    let movements = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM stock_ledger WHERE business_id=1
         AND reference_type='pos_order' AND reference_id=43",
    )
    .fetch_one(&mut *tx)
    .await?;
    assert_eq!(movements, 0);

    let ledger = "SELECT business_id,product_id,CAST(quantity_change * 1000 AS SIGNED)
                  FROM stock_ledger WHERE business_id IN (1,2) AND reference_type='pos_order'
                  AND reference_id=42 ORDER BY id LIMIT 5";
    let mut expected = vec![(1, 11, -377), (1, 15, -2000)];
    assert_eq!(
        sqlx::query_as::<_, (i64, i64, i64)>(ledger)
            .fetch_all(&mut *tx)
            .await?,
        expected
    );

    apply_payload(&mut tx, 1, 42, sale, true).await?;
    apply_payload(&mut tx, 1, 42, sale, true).await?;
    expected.extend([(1, 11, 377), (1, 15, 2000)]);
    assert_eq!(
        sqlx::query_as::<_, (i64, i64, i64)>(ledger)
            .fetch_all(&mut *tx)
            .await?,
        expected
    );
    let restored = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM stock_levels s JOIN stock_locations l
         ON l.business_id=s.business_id AND l.id=s.location_id
         WHERE s.business_id=1 AND l.source_table='pos_locations' AND l.source_id=8
         AND s.product_id IN (11,15) AND s.on_hand=0",
    )
    .fetch_one(&mut *tx)
    .await?;
    assert_eq!(restored, 2);
    tx.rollback().await
}
