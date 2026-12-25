use onion_erp_stock_transfers::{
    application::StockTransferRepository,
    domain::{StockTransferInput, StockTransferItemInput, STOCK_TRANSFER_REFERENCE_NOT_FOUND},
    infrastructure::{
        pos::{lookup_location, lookup_locations},
        SqlxStockTransferRepository,
    },
};
use sqlx::{mysql::MySqlPoolOptions, MySqlPool};
use std::collections::BTreeMap;

async fn fixture(tables: &[&str]) -> sqlx::Result<MySqlPool> {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in tables {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_copy LIKE {table}; ALTER TABLE test_copy RENAME TO {table}"
        )))
        .execute(&pool)
        .await?;
    }
    Ok(pool)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn many_branches_resolve_like_one_at_a_time() -> sqlx::Result<()> {
    // The lookups share one connection, and MySQL cannot open a temporary table twice in a
    // UNION, so this uses real tables inside a transaction that is rolled back.
    let pool = fixture(&[]).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name,is_active) VALUES
            (9101,9001,9001,'Direct',1),(9102,9001,9001,' CAFÉ ',1),(9103,9001,9001,'Twin',1),
            (9104,9001,9001,'twin',1),(9105,9001,9001,'Closed',0),(9106,9001,9001,'Unstocked',1),
            (9107,9001,9001,'Default',1),(9108,9002,9002,'Direct',1),(9109,9003,9003,'Only',1);
         INSERT INTO pos_locations(id,owner_id,business_id,name,warehouse_id) VALUES
            (9201,9001,9001,'By link',9101),(9202,9001,9001,'cafe',NULL),(9203,9001,9001,'Twin',NULL),
            (9204,9001,9001,'Closed',0),(9205,9001,9001,'Unstocked',NULL),(9206,9001,9001,' ',NULL),
            (9207,9001,9001,'Foreign link',9108),(9208,9001,9001,'Cafe',NULL),
            (9209,9002,9002,'Other business',NULL),(9210,9003,9003,'Anything',NULL),
            (9211,9004,9004,'No warehouse',NULL),(9212,9004,9004,'No stock',NULL);
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name) VALUES
            (9301,9001,9001,'warehouse','erp_warehouses',9101,'a'),(9302,9001,9001,'warehouse','erp_warehouses',9102,'b'),
            (9303,9001,9001,'warehouse','erp_warehouses',9103,'c'),(9305,9001,9001,'warehouse','erp_warehouses',9105,'d'),
            (9308,9002,9002,'warehouse','erp_warehouses',9108,'e'),(9309,9003,9003,'warehouse','erp_warehouses',9109,'f'),
            (9311,9004,9004,'pos_branch','pos_locations',9211,'g'),(9312,9001,9001,'pos_branch','pos_locations',9203,'h');",
    )
    .execute(&mut *tx)
    .await?;
    let branches = (9201..=9213).collect::<Vec<i64>>();
    for with_default in [false, true] {
        if with_default {
            sqlx::raw_sql(
                "INSERT INTO erp_business_settings(business_id,default_warehouse_id) VALUES(9001,9107);
                 INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name)
                    VALUES (9307,9001,9001,'warehouse','erp_warehouses',9107,'i');",
            )
            .execute(&mut *tx)
            .await?;
        }
        for business in [9001, 9002, 9003, 9004] {
            let together = lookup_locations(&mut tx, business, &branches).await?;
            let mut single = BTreeMap::new();
            for branch in &branches {
                single.insert(*branch, lookup_location(&mut tx, business, *branch).await?);
            }
            // Branches of other businesses resolve to nothing one at a time.
            for (branch, location) in single {
                assert_eq!(
                    together.get(&branch).copied().unwrap_or_default(),
                    location,
                    "business {business} branch {branch} default {with_default}"
                );
            }
        }
        let main = lookup_locations(&mut tx, 9001, &branches).await?;
        let twin = if with_default { 9307 } else { 9312 };
        assert_eq!((main[&9201], main[&9202], main[&9203]), (9301, 9302, twin));
        // A link to another business's warehouse is ignored, like no link at all.
        let foreign = if with_default { 9307 } else { 0 };
        assert_eq!((main[&9205], main[&9207], main.len()), (0, foreign, 8));
    }
    assert!(lookup_locations(&mut tx, 9001, &[]).await?.is_empty());
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn transfers_check_every_product_and_keep_line_order() -> sqlx::Result<()> {
    let pool = fixture(&[
        "erp_stock_transfers",
        "erp_stock_transfer_items",
        "erp_warehouses",
    ])
    .await?;
    sqlx::raw_sql(
        // Its full-text index cannot be copied to a temporary table.
        "CREATE TEMPORARY TABLE test_copy AS SELECT * FROM erp_products LIMIT 0;
         ALTER TABLE test_copy RENAME TO erp_products;
         INSERT INTO erp_products(id,owner_id,business_id,name) VALUES (21,1,1,'Milk'),(22,1,1,'Tea'),(24,2,2,'Other');
         INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES (1,1,1,'A'),(2,1,1,'B');",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxStockTransferRepository::new(pool);
    let input = |items: &[(i64, f64)]| StockTransferInput {
        from_warehouse_id: 1,
        to_warehouse_id: 2,
        notes: String::new(),
        items: items
            .iter()
            .map(|(product_id, quantity)| StockTransferItemInput {
                product_id: *product_id,
                quantity: *quantity,
            })
            .collect(),
    };
    assert_eq!(
        repository
            .create_stock_transfer(1, &input(&[(21, 1.), (24, 1.)]))
            .await,
        Err(STOCK_TRANSFER_REFERENCE_NOT_FOUND.to_string())
    );
    let id = repository
        .create_stock_transfer(1, &input(&[(22, 1.125), (21, 2.), (22, 3.)]))
        .await
        .unwrap();
    let saved = repository.get_by_id(1, id).await.unwrap();
    assert_eq!(
        saved
            .items
            .iter()
            .map(|item| (item.product_id, item.quantity))
            .collect::<Vec<_>>(),
        [(22, 1.125), (21, 2.), (22, 3.)]
    );
    Ok(())
}
