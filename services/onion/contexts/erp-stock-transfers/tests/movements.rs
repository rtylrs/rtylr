use onion_erp_stock_transfers::{
    application::StockTransferRepository,
    domain::INSUFFICIENT_STOCK,
    infrastructure::{pos::apply_payload, SqlxStockTransferRepository},
};
use sqlx::{mysql::MySqlPoolOptions, MySqlConnection, MySqlPool};

async fn connect() -> sqlx::Result<MySqlPool> {
    MySqlPoolOptions::new()
        .max_connections(16)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
}

/// Each test uses its own business, because concurrent requests need committed rows.
async fn clean(pool: &MySqlPool, business: i64) -> sqlx::Result<()> {
    sqlx::query("DELETE i FROM erp_stock_transfer_items i JOIN erp_stock_transfers t ON t.id=i.transfer_id WHERE t.business_id=?")
        .bind(business)
        .execute(pool)
        .await?;
    for table in [
        "erp_stock_transfers",
        "inventory_cost_layers",
        "stock_ledger",
        "stock_levels",
        "stock_pos_sales",
        "stock_locations",
        "erp_recipe_lines",
        "erp_recipes",
        "erp_products",
        "erp_warehouses",
        "erp_business_settings",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id=?"
        )))
        .bind(business)
        .execute(pool)
        .await?;
    }
    Ok(())
}

type Move = (i64, String, String, String, String);
async fn ledger(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<Vec<Move>> {
    sqlx::query_as(
        "SELECT product_id,CONCAT(location_id,' ',entry_type),CAST(quantity_change AS CHAR),
         CAST(quantity_before AS CHAR),CAST(quantity_after AS CHAR)
         FROM stock_ledger WHERE business_id=? ORDER BY id",
    )
    .bind(business)
    .fetch_all(conn)
    .await
}
async fn layers(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar(
        "SELECT CONCAT(location_id,' ',product_id,' ',CAST(quantity_remaining AS DOUBLE),' @ ',CAST(unit_cost AS DOUBLE))
         FROM inventory_cost_layers WHERE business_id=? AND quantity_remaining>0 ORDER BY id",
    )
    .bind(business)
    .fetch_all(conn)
    .await
}
async fn totals(conn: &mut MySqlConnection, business: i64) -> sqlx::Result<Vec<(i64, String)>> {
    sqlx::query_as(
        "SELECT id,CAST(stock_quantity AS CHAR) FROM erp_products WHERE business_id=? ORDER BY id",
    )
    .bind(business)
    .fetch_all(conn)
    .await
}
fn moved(product: i64, kind: &str, change: &str, before: &str, after: &str) -> Move {
    let text = str::to_string;
    (product, text(kind), text(change), text(before), text(after))
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn a_sale_moves_every_product_in_order_and_its_refund_restores_them() -> sqlx::Result<()> {
    let pool = connect().await?;
    let mut tx = pool.begin().await?;
    // 1 has two cost layers, 2 is already negative, 3 was never stocked, 4 is not tracked.
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES(940101,9401,9401,'Main');
         INSERT INTO erp_business_settings(business_id,default_warehouse_id) VALUES(9401,940101);
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name)
            VALUES(940100,9401,9401,'warehouse','erp_warehouses',940101,'Main');
         INSERT INTO erp_products(id,owner_id,business_id,name,track_inventory,stock_quantity,cost_price) VALUES
            (940101,9401,9401,'Milk',1,5,2),(940102,9401,9401,'Tea',1,-1,3),(940103,9401,9401,'Cup',1,0,0.5),
            (940104,9401,9401,'Water',NULL,0,1),(940105,9401,9401,'Latte',1,0,9);
         INSERT INTO erp_recipes(id,business_id,product_id,version,created_by) VALUES(940105,9401,940105,1,1);
         INSERT INTO erp_recipe_lines(business_id,recipe_id,ingredient_product_id,quantity,position) VALUES
            (9401,940105,940103,1,0),(9401,940105,940101,0.25,1);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (9401,9401,940100,940101,5),(9401,9401,940100,940102,-1);
         INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost,received_at) VALUES
            (9401,9401,940101,940100,4,1.75,'2026-02-01'),(9401,9401,940101,940100,1,1.5,'2026-01-01');",
    )
    .execute(&mut *tx)
    .await?;
    // Latte uses milk and a cup, and milk is also sold on two lines of its own.
    let sale = r#"{"items":[{"product_id":940102,"quantity":1.5},{"product_id":940105,"quantity":2},
        {"product_id":940101,"quantity":1},{"product_id":940104,"quantity":1},{"product_id":940101,"quantity":0.333}]}"#;
    for _ in 0..2 {
        apply_payload(&mut tx, 9401, 7, sale, false).await?;
    }
    let sold = "940100 sale";
    let mut expected = vec![
        moved(940101, sold, "-1.833", "5.000", "3.167"),
        moved(940102, sold, "-1.500", "-1.000", "-2.500"),
        moved(940103, sold, "-2.000", "0.000", "-2.000"),
    ];
    assert_eq!(ledger(&mut tx, 9401).await?, expected);
    // The older layer goes first.
    assert_eq!(layers(&mut tx, 9401).await?, ["940100 940101 3.167 @ 1.75"]);

    for _ in 0..2 {
        apply_payload(&mut tx, 9401, 7, sale, true).await?;
    }
    let back = "940100 return";
    expected.extend([
        moved(940101, back, "1.833", "3.167", "5.000"),
        moved(940102, back, "1.500", "-2.500", "-1.000"),
        moved(940103, back, "2.000", "-2.000", "0.000"),
    ]);
    assert_eq!(ledger(&mut tx, 9401).await?, expected);
    // Stock that only fills a negative level opens no layer.
    assert_eq!(
        layers(&mut tx, 9401).await?,
        ["940100 940101 3.167 @ 1.75", "940100 940101 1.833 @ 2"]
    );
    let quantity = |id, quantity: &str| (id, quantity.to_string());
    assert_eq!(
        totals(&mut tx, 9401).await?,
        [
            quantity(940101, "5.000"),
            quantity(940102, "-1.000"),
            quantity(940103, "0.000"),
            quantity(940104, "0.000"),
            quantity(940105, "0.000"),
        ]
    );
    tx.rollback().await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn a_transfer_carries_its_costs_once_and_fails_as_a_whole() -> sqlx::Result<()> {
    let pool = connect().await?;
    clean(&pool, 9402).await?;
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES(940201,9402,9402,'From'),(940202,9402,9402,'To');
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name) VALUES
            (940201,9402,9402,'warehouse','erp_warehouses',940201,'From'),(940202,9402,9402,'warehouse','erp_warehouses',940202,'To');
         INSERT INTO erp_products(id,owner_id,business_id,name,stock_quantity,cost_price) VALUES
            (940201,9402,9402,'Milk',5,2),(940202,9402,9402,'Tea',1,3);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (9402,9402,940201,940201,6),(9402,9402,940202,940201,-1),(9402,9402,940201,940202,1);
         INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost,received_at) VALUES
            (9402,9402,940201,940201,1,1.5,'2026-01-01'),(9402,9402,940201,940201,1,1.75,'2026-02-01');
         INSERT INTO erp_stock_transfers(id,owner_id,business_id,from_warehouse_id,to_warehouse_id,status) VALUES
            (940201,9402,9402,940201,940202,'draft'),(940202,9402,9402,940201,940202,'draft');
         INSERT INTO erp_stock_transfer_items(transfer_id,product_id,quantity) VALUES
            (940201,940202,1),(940201,940201,3),(940201,940201,1.5),
            (940202,940201,0.5),(940202,940202,0.001);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxStockTransferRepository::new(pool.clone());
    for _ in 0..2 {
        repository
            .update_stock_transfer_status(9402, 940201, "received")
            .await
            .unwrap();
    }
    let mut conn = pool.acquire().await?;
    let expected = vec![
        moved(940201, "940201 transfer_out", "-4.500", "6.000", "1.500"),
        moved(940201, "940202 transfer_in", "4.500", "-1.000", "3.500"),
        moved(940202, "940201 transfer_out", "-1.000", "1.000", "0.000"),
        moved(940202, "940202 transfer_in", "1.000", "0.000", "1.000"),
    ];
    assert_eq!(ledger(&mut conn, 9402).await?, expected);
    // What the source layers do not cover takes the product's cost price.
    let costs = [
        "940202 940201 1 @ 1.5",
        "940202 940201 1 @ 1.75",
        "940202 940201 1.5 @ 2",
        "940202 940202 1 @ 3",
    ];
    assert_eq!(layers(&mut conn, 9402).await?, costs);

    // The first product has enough and the second does not.
    assert_eq!(
        repository
            .update_stock_transfer_status(9402, 940202, "received")
            .await,
        Err(INSUFFICIENT_STOCK.to_string())
    );
    assert_eq!(ledger(&mut conn, 9402).await?, expected);
    assert_eq!(layers(&mut conn, 9402).await?, costs);
    assert_eq!(
        totals(&mut conn, 9402).await?,
        [(940201, "5.000".to_string()), (940202, "1.000".to_string())]
    );
    drop(conn);
    clean(&pool, 9402).await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn simultaneous_sales_of_the_same_products_all_count_once() -> sqlx::Result<()> {
    let pool = connect().await?;
    clean(&pool, 9403).await?;
    // Products 5 and 6 have no stock row yet, so the first sales race to create it.
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES(940301,9403,9403,'Main');
         INSERT INTO erp_business_settings(business_id,default_warehouse_id) VALUES(9403,940301);
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name)
            VALUES(940300,9403,9403,'warehouse','erp_warehouses',940301,'Main');
         INSERT INTO erp_products(id,owner_id,business_id,name,stock_quantity)
            VALUES(940301,9403,9403,'1',100),(940302,9403,9403,'2',100),(940303,9403,9403,'3',100),
                (940304,9403,9403,'4',100),(940305,9403,9403,'5',0),(940306,9403,9403,'6',0);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (9403,9403,940300,940301,100),(9403,9403,940300,940302,100),
            (9403,9403,940300,940303,100),(9403,9403,940300,940304,100);",
    )
    .execute(&pool)
    .await?;
    let mut sales = tokio::task::JoinSet::new();
    for order in 0..12_i64 {
        // Each order skips one product and lists the rest forwards or backwards.
        let mut lines = (0..6)
            .filter(|product| *product != order % 6)
            .map(|product| format!(r#"{{"product_id":{},"quantity":1.5}}"#, 940301 + product))
            .collect::<Vec<_>>();
        if order % 2 == 1 {
            lines.reverse();
        }
        let payload = format!(r#"{{"items":[{}]}}"#, lines.join(","));
        // The immediate delivery and the worker can apply one payment together.
        for _ in 0..2 {
            let (pool, payload) = (pool.clone(), payload.clone());
            sales.spawn(async move {
                let mut tx = pool.begin().await?;
                apply_payload(&mut tx, 9403, 100 + order, &payload, false).await?;
                tx.commit().await
            });
        }
    }
    let mut failed = Vec::new();
    while let Some(sale) = sales.join_next().await {
        if let Err(error) = sale.unwrap() {
            failed.push(error.to_string());
        }
    }
    let mut conn = pool.acquire().await?;
    let moves = ledger(&mut conn, 9403).await?;
    let totals = totals(&mut conn, 9403).await?;
    let mut levels = std::collections::BTreeMap::new();
    let mut unbroken = true;
    for (product, _, _, before, after) in &moves {
        let previous = levels.insert(*product, after.clone());
        unbroken &= previous.is_none_or(|previous| previous == *before);
    }
    drop(conn);
    clean(&pool, 9403).await?;
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(moves.len(), 60);
    assert!(unbroken, "a sale started from a stale level");
    // Ten orders of 1.5 each.
    let expected = (0..6)
        .map(|product| {
            let left = if product < 4 { "85.000" } else { "-15.000" };
            (940301 + product, left.to_string())
        })
        .collect::<Vec<_>>();
    assert_eq!(levels.into_iter().collect::<Vec<_>>(), expected);
    assert_eq!(totals, expected);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn simultaneous_transfers_of_neighbouring_products_do_not_deadlock() -> sqlx::Result<()> {
    let pool = connect().await?;
    clean(&pool, 9404).await?;
    // Transfer 1 moves the odd products and transfer 2 the even ones, from Main to Shop.
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES(940401,9404,9404,'Main'),(940402,9404,9404,'Shop');
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name) VALUES
            (940401,9404,9404,'warehouse','erp_warehouses',940401,'Main'),(940402,9404,9404,'warehouse','erp_warehouses',940402,'Shop');
         INSERT INTO erp_products(id,owner_id,business_id,name,track_inventory,stock_quantity,cost_price) VALUES
            (940401,9404,9404,'A',1,5,2),(940402,9404,9404,'B',1,5,2),(940403,9404,9404,'C',1,5,2),
            (940404,9404,9404,'D',1,5,2),(940405,9404,9404,'E',1,5,2),(940406,9404,9404,'F',1,5,2);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand)
            SELECT 9404,9404,l.id,p.id,IF(l.id=940401,5,0) FROM erp_products p JOIN stock_locations l ON l.business_id=9404 WHERE p.business_id=9404;
         INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost)
            SELECT 9404,9404,id,940401,5,2 FROM erp_products WHERE business_id=9404 ORDER BY id;
         INSERT INTO erp_stock_transfers(id,owner_id,business_id,from_warehouse_id,to_warehouse_id,status) VALUES
            (940401,9404,9404,940401,940402,'in_transit'),(940402,9404,9404,940401,940402,'in_transit');
         INSERT INTO erp_stock_transfer_items(transfer_id,product_id,quantity) VALUES
            (940401,940401,3),(940401,940403,3),(940401,940405,3),(940402,940402,3),(940402,940404,3),(940402,940406,3);",
    )
    .execute(&pool)
    .await?;
    // Holding each transfer's last cost layer makes both wait with their other layers locked.
    let mut pause = pool.begin().await?;
    let held: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM inventory_cost_layers WHERE business_id=9404 AND product_id>=940405 FOR UPDATE",
    )
    .fetch_all(&mut *pause)
    .await?;
    assert_eq!(held.len(), 2);
    let repository = SqlxStockTransferRepository::new(pool.clone());
    let release = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        pause.rollback().await
    };
    let (first, second, released) = tokio::join!(
        repository.update_stock_transfer_status(9404, 940401, "received"),
        repository.update_stock_transfer_status(9404, 940402, "received"),
        release,
    );
    released?;
    assert_eq!((first, second), (Ok(()), Ok(())));

    let mut conn = pool.acquire().await?;
    let mut stored = layers(&mut conn, 9404).await?;
    stored.sort();
    let expected: Vec<_> = [(940401, 2), (940402, 3)]
        .into_iter()
        .flat_map(|(place, left)| {
            (940401..=940406).map(move |product| format!("{place} {product} {left} @ 2"))
        })
        .collect();
    assert_eq!(stored, expected);
    clean(&pool, 9404).await
}
