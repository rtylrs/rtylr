use onion_erp_inventory::infrastructure::Store as Inventory;
use onion_erp_products::infrastructure::Store as Products;
use onion_erp_stock_transfers::infrastructure::pos::apply_payload;
use sqlx::MySqlPool;

async fn connect() -> sqlx::Result<MySqlPool> {
    MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await
}

async fn clean(pool: &MySqlPool, business: i64) -> sqlx::Result<()> {
    for table in [
        "inventory_cost_layers",
        "stock_ledger",
        "stock_levels",
        "stock_pos_sales",
        "stock_locations",
        "erp_products",
        "erp_categories",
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

/// What the Operations dashboard, the Valuation page and the Balance Sheet show.
async fn three_screens(pool: &MySqlPool, business: i64) -> sqlx::Result<(f64, f64, f64)> {
    let dashboard = Products(pool.clone()).dashboard(business).await?;
    let (rows, _, total_value) = Inventory(pool.clone()).valuation(business, 500, 0).await?;
    let per_location = rows.iter().map(|row| row.total_value).sum();
    Ok((dashboard.inventory_value, per_location, total_value))
}

fn close(actual: (f64, f64, f64), expected: f64) -> bool {
    [actual.0, actual.1, actual.2]
        .iter()
        .all(|value| (value - expected).abs() < 1e-6)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to isolated migrated MySQL"]
async fn the_dashboard_values_stock_like_valuation_and_the_balance_sheet() -> sqlx::Result<()> {
    let pool = connect().await?;
    for business in [9431, 9432] {
        clean(&pool, business).await?;
    }
    // Beans were bought at 8 and then at 12 while cost_price still says 10.
    // Milk is oversold at the cafe, which also kept a stray layer, and stocked at the roastery.
    // Cups have none; Syrup is inactive and Napkins are not tracked, so neither counts.
    sqlx::raw_sql(
        "INSERT INTO erp_warehouses(id,owner_id,business_id,name) VALUES
            (943101,9431,9431,'Roastery'),(943201,9432,9432,'Other roastery');
         INSERT INTO erp_business_settings(business_id,default_warehouse_id) VALUES(9431,943101),(9432,943201);
         INSERT INTO stock_locations(id,owner_id,business_id,kind,source_table,source_id,name) VALUES
            (943100,9431,9431,'warehouse','erp_warehouses',943101,'Roastery'),
            (943110,9431,9431,'pos_branch','pos_locations',943111,'Cafe'),
            (943200,9432,9432,'warehouse','erp_warehouses',943201,'Other roastery');
         INSERT INTO erp_categories(id,owner_id,business_id,name) VALUES(943101,9431,9431,'Coffee');
         INSERT INTO erp_products(id,owner_id,business_id,category_id,name,track_inventory,is_active,stock_quantity,cost_price) VALUES
            (943101,9431,9431,943101,'Beans',1,1,10,10),
            (943102,9431,9431,NULL,'Milk',1,1,-1,2),
            (943103,9431,9431,NULL,'Cups',1,1,0,0.5),
            (943104,9431,9431,NULL,'Syrup',1,0,4,3),
            (943105,9431,9431,NULL,'Napkins',0,1,10,0.1),
            (943201,9432,9432,NULL,'Beans',1,1,3,1);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
            (9431,9431,943100,943101,10),(9431,9431,943100,943102,2),(9431,9431,943110,943102,-3),
            (9431,9431,943100,943103,0),(9431,9431,943100,943104,4),(9431,9431,943100,943105,10),
            (9432,9432,943200,943201,3);
         INSERT INTO inventory_cost_layers(owner_id,business_id,product_id,location_id,quantity_remaining,unit_cost,received_at) VALUES
            (9431,9431,943101,943100,5,8,'2026-01-01'),(9431,9431,943101,943100,5,12,'2026-02-01'),
            (9431,9431,943102,943100,2,1.5,'2026-01-01'),(9431,9431,943102,943110,1,5,'2026-01-01'),
            (9431,9431,943104,943100,4,3,'2026-01-01'),(9431,9431,943105,943100,10,0.1,'2026-01-01'),
            (9432,9432,943201,943200,3,7,'2026-01-01');",
    )
    .execute(&pool)
    .await?;
    // Selling six beans uses up the older layer at 8 and one bean at 12.
    let mut tx = pool.begin().await?;
    apply_payload(
        &mut tx,
        9431,
        943101,
        r#"{"items":[{"product_id":943101,"quantity":6}]}"#,
        false,
    )
    .await?;
    tx.commit().await?;

    // 4 beans at 12 and 2 milk at 1.5. Negative and zero stock count as nothing.
    let first = three_screens(&pool, 9431).await?;
    assert!(close(first, 51.), "{first:?}");
    // A page past the end still carries the total the Balance Sheet reads.
    let (rows, groups, past_end) = Inventory(pool.clone()).valuation(9431, 500, 10).await?;
    assert_eq!((rows.len(), groups, past_end), (0, 2, 51.));
    let second = three_screens(&pool, 9432).await?;
    assert!(close(second, 21.), "{second:?}");
    for business in [9431, 9432] {
        clean(&pool, business).await?;
    }
    Ok(())
}
