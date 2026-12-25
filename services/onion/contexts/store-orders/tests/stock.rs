use onion_store_orders::{
    application::StoreOrderRepository,
    domain::{StoreOrderError, StoreOrderInput},
    infrastructure::SqlxStoreOrderRepository,
};
use sqlx::MySqlPool;

const TABLES: [&str; 7] = [
    "inventory_cost_layers",
    "stock_ledger",
    "stock_levels",
    "stock_locations",
    "erp_products",
    "erp_warehouses",
    "erp_business_settings",
];

async fn clean(pool: &MySqlPool) -> sqlx::Result<()> {
    sqlx::raw_sql(
        "DELETE i FROM store_order_items i JOIN store_orders o ON o.id=i.order_id WHERE o.business_id=9211;
         DELETE FROM store_orders WHERE business_id=9211;",
    )
    .execute(pool)
    .await?;
    for table in TABLES {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=9211"
        )))
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn rows(pool: &MySqlPool, sql: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_order_moves_its_products_together_and_cancelling_returns_them() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    clean(&pool).await?;
    // 1 has two cost layers, 2 does not track stock, 3 does by default, 4 is inactive.
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES(921101,9211,9211,'Main');
         INSERT INTO erp_business_settings(business_id,default_warehouse_id) VALUES(9211,921101);
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name)
            VALUES(921100,9211,9211,'warehouse','erp_warehouses',921101,'Main');
         INSERT INTO erp_products(id,owner_id,business_id,name,track_inventory,stock_quantity,cost_price,is_active) VALUES
            (921101,9211,9211,'Milk',1,5,2,1),(921102,9211,9211,'Card',0,0,1,1),
            (921103,9211,9211,'Tea',NULL,4,3,1),(921104,9211,9211,'Old',1,9,1,0);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (9211,9211,921100,921101,5),(9211,9211,921100,921103,4);
         INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost,received_at) VALUES
            (9211,9211,921101,921100,2,1,'2026-01-01'),(9211,9211,921101,921100,3,2,'2026-01-02');
         INSERT INTO store_orders(id,owner_id,business_id,status) VALUES
            (921101,9211,9211,'pending'),(921102,9211,9211,'pending'),(921103,9211,9211,'pending'),(921104,9211,9211,'pending');
         INSERT INTO store_order_items(order_id,product_id,name,quantity) VALUES
            (921101,921103,'Tea',1),(921101,921101,'Milk',2),(921101,921102,'Card',7),(921101,921101,'Milk',1),(921101,NULL,'Gift',1),
            (921102,921101,'Milk',1),(921102,921103,'Tea',99),
            (921103,921101,'Milk',1),(921103,921104,'Old',1),
            (921104,921103,'Tea',99),(921104,921104,'Old',1);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxStoreOrderRepository::new(pool.clone());
    let set = |id, status: &str| {
        let input = StoreOrderInput {
            status: status.into(),
            shipping_address: "{}".into(),
            ..Default::default()
        };
        repository.update(9211, id, input)
    };
    let ledger = "SELECT CONCAT_WS(' ',reference_id-921100,product_id-921100,entry_type,CAST(quantity_change AS DOUBLE),CAST(quantity_before AS DOUBLE),CAST(quantity_after AS DOUBLE),note) FROM stock_ledger WHERE business_id=9211 ORDER BY id";
    let stock = "SELECT CONCAT_WS(' ',p.id-921100,CAST(p.stock_quantity AS DOUBLE),CAST(l.on_hand AS DOUBLE)) FROM erp_products p JOIN stock_levels l ON l.product_id=p.id AND l.business_id=p.business_id WHERE p.business_id=9211 ORDER BY p.id";
    let layers = "SELECT CONCAT_WS(' ',product_id-921100,CAST(quantity_remaining AS DOUBLE),CAST(unit_cost AS DOUBLE)) FROM inventory_cost_layers WHERE business_id=9211 AND quantity_remaining>0 ORDER BY id";

    set(921101, "confirmed").await.unwrap();
    let sold = [
        "1 1 sale -3 5 2 store order confirmation",
        "1 3 sale -1 4 3 store order confirmation",
    ];
    assert_eq!(rows(&pool, ledger).await?, sold);
    assert_eq!(rows(&pool, stock).await?, ["1 2 2", "3 3 3"]);
    assert_eq!(rows(&pool, layers).await?, ["1 2 2"]);

    // A shortage or a missing product stops the whole order, whichever comes first.
    assert_eq!(
        set(921102, "confirmed").await,
        Err(StoreOrderError::InsufficientStock)
    );
    assert_eq!(
        set(921103, "confirmed").await,
        Err(StoreOrderError::Other(
            "store order product 921104 not found for business 9211".into()
        ))
    );
    assert_eq!(
        set(921104, "confirmed").await,
        Err(StoreOrderError::InsufficientStock)
    );
    assert_eq!(rows(&pool, ledger).await?, sold);
    assert_eq!(rows(&pool, stock).await?, ["1 2 2", "3 3 3"]);

    set(921101, "cancelled").await.unwrap();
    assert_eq!(
        rows(&pool, ledger).await?[2..],
        [
            "1 1 return 3 2 5 store order cancellation/refund",
            "1 3 return 1 3 4 store order cancellation/refund",
        ]
    );
    assert_eq!(rows(&pool, stock).await?, ["1 5 5", "3 4 4"]);
    assert_eq!(rows(&pool, layers).await?, ["1 2 2", "1 3 2", "3 1 3"]);
    clean(&pool).await
}
