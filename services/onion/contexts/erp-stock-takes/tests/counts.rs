use onion_erp_stock_takes::{
    domain::{StockTakeError, StockTakeInput, StockTakeItemInput, StockTakeUpdateInput},
    infrastructure::SqlxStockTakeRepository,
};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};

async fn fixture() -> sqlx::Result<MySqlPool> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "erp_stock_takes",
        "erp_stock_take_items",
        "erp_inventory_transactions",
        "erp_outbox",
        "stock_locations",
        "stock_levels",
        "stock_ledger",
        "inventory_cost_layers",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table}"
        )))
        .execute(&pool)
        .await?;
    }
    sqlx::raw_sql(
        // Its full-text index cannot be copied to a temporary table.
        "CREATE TEMPORARY TABLE test_copy AS SELECT * FROM erp_products LIMIT 0;
         ALTER TABLE test_copy RENAME TO erp_products, ADD PRIMARY KEY (id);
         INSERT INTO erp_products(id,owner_id,business_id,name) VALUES
            (21,1,1,'Milk'),(22,1,1,'Tea'),(23,1,1,'Sugar'),(24,2,2,'Other');
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name)
            VALUES (5,1,1,'warehouse','native',0,'Main'),(6,1,1,'warehouse','erp_warehouses',9,'Second');
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (1,1,5,21,4.5),(1,1,5,22,-2),(1,1,6,23,8);",
    )
    .execute(&pool)
    .await?;
    Ok(pool)
}

fn lines(items: &[(i64, f64)]) -> Vec<StockTakeItemInput> {
    items
        .iter()
        .map(|(product_id, counted_qty)| StockTakeItemInput {
            product_id: *product_id,
            counted_qty: *counted_qty,
            ..Default::default()
        })
        .collect()
}

type Row = (i64, String, Option<String>, Option<String>);
async fn rows(pool: &MySqlPool, take: i64) -> sqlx::Result<Vec<Row>> {
    sqlx::query_as("SELECT product_id,CAST(expected_qty AS CHAR),CAST(counted_qty AS CHAR),CAST(variance AS CHAR) FROM erp_stock_take_items WHERE stock_take_id=? ORDER BY id")
        .bind(take).fetch_all(pool).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn counts_are_saved_per_product_and_reconcile_stock() -> sqlx::Result<()> {
    let pool = fixture().await?;
    let repository = SqlxStockTakeRepository::new(pool.clone());
    let create = |items| StockTakeInput {
        items: lines(items),
        ..Default::default()
    };
    let foreign = repository
        .create_stock_take(1, &create(&[(21, 0.), (24, 0.)]))
        .await;
    assert_eq!(foreign, Err(StockTakeError::ReferenceNotFound));
    let other = repository
        .create_stock_take(1, &create(&[(21, 0.)]))
        .await
        .unwrap();
    let take = repository
        .create_stock_take(1, &create(&[(23, 0.), (21, 0.), (22, 0.)]))
        .await
        .unwrap();
    let expected =
        |product: i64, quantity: &str| (product, quantity.to_string(), None::<String>, None);
    let untouched = [
        expected(23, "0.000"),
        expected(21, "4.500"),
        expected(22, "0.000"),
    ];
    assert_eq!(rows(&pool, take).await?, untouched);

    let update = |status: &str, items| StockTakeUpdateInput {
        id: take,
        status: status.into(),
        items: lines(items),
        ..Default::default()
    };
    for (status, items, error) in [
        (
            "in_progress",
            &[(21, 1.), (24, 1.)][..],
            StockTakeError::ReferenceNotFound,
        ),
        (
            "in_progress",
            &[(21, 1.), (21, 1.)],
            StockTakeError::Incomplete,
        ),
        (
            "in_progress",
            &[(21, 1.), (22, -1.)],
            StockTakeError::Incomplete,
        ),
        ("completed", &[(21, 1.)], StockTakeError::Incomplete),
    ] {
        assert_eq!(
            repository
                .update_stock_take(1, &update(status, items))
                .await,
            Err(error)
        );
        assert_eq!(rows(&pool, take).await?, untouched);
    }

    repository
        .update_stock_take(1, &update("in_progress", &[(22, 1.25)]))
        .await
        .unwrap();
    // Saving the same counts again matches the rows without changing them.
    for status in ["in_progress", "in_progress", "completed"] {
        repository
            .update_stock_take(1, &update(status, &[(21, 3.125), (22, 1.25), (23, 0.)]))
            .await
            .unwrap();
    }
    let counted = |product: i64, expected: &str, counted: &str, variance: &str| {
        (
            product,
            expected.to_string(),
            Some(counted.to_string()),
            Some(variance.to_string()),
        )
    };
    assert_eq!(
        rows(&pool, take).await?,
        [
            counted(23, "0.000", "0.000", "0.000"),
            counted(21, "4.500", "3.125", "-1.375"),
            counted(22, "0.000", "1.250", "1.250"),
        ]
    );
    assert_eq!(rows(&pool, other).await?, [expected(21, "4.500")]);
    let levels: Vec<(i64, String)> = sqlx::query_as(
        "SELECT product_id,CAST(on_hand AS CHAR) FROM stock_levels WHERE location_id=5 ORDER BY product_id",
    )
    .fetch_all(&pool)
    .await?;
    let level = |product: i64, quantity: &str| (product, quantity.to_string());
    assert_eq!(
        levels,
        [level(21, "3.125"), level(22, "1.250"), level(23, "0.000")]
    );
    Ok(())
}
