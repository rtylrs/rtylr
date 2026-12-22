use crate::{
    domain::{products, signed_change},
    infrastructure::Store,
};
use onion_erp_stock_transfers::infrastructure::adjustment::{adjust, Error};

#[test]
fn stock_inputs() {
    assert_eq!(products(",3, 3, 2,").unwrap(), [2, 3]);
    assert!(products("1,0").is_err());
    assert!(products(
        &(1..=101)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    )
    .is_err());
    assert!(signed_change("sale", -1., 0).is_err());
    assert_eq!(signed_change("waste", 2., 0), Ok(-2.));
    assert_eq!(signed_change("adjustment", -2., 0), Ok(-2.));
}

#[tokio::test]
#[ignore = "isolated ERP inventory database"]
async fn adjustments_update_both_ledgers_and_valuation() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/inventory").await?;
    sqlx::raw_sql(include_str!(
        "../../pos-orders/src/infrastructure/delivery/fixtures.sql"
    ))
    .execute(&pool)
    .await?;
    sqlx::raw_sql("ALTER TABLE erp_products ADD owner_id BIGINT DEFAULT 1, ADD name TEXT, ADD sku TEXT, ADD unit TEXT, ADD low_stock_threshold DECIMAL(14,3), ADD reorder_quantity DECIMAL(14,3), ADD sale_price DECIMAL(14,3) DEFAULT 4, ADD is_active BOOLEAN DEFAULT TRUE, ADD category_id BIGINT;
    UPDATE erp_products SET name='Milk',low_stock_threshold=12;
    CREATE TABLE erp_categories(id BIGINT,business_id BIGINT,name TEXT);
    CREATE TABLE erp_inventory_transactions(owner_id BIGINT,business_id BIGINT,product_id BIGINT,type TEXT,quantity_change DECIMAL(14,3),quantity_before DECIMAL(14,3),quantity_after DECIMAL(14,3),notes TEXT);").execute(&pool).await?;
    let store = Store(pool.clone());
    assert!(matches!(
        adjust(&pool, 2, 10, 4, "purchase", 2., "").await,
        Err(Error::Product)
    ));
    assert!(matches!(
        adjust(&pool, 1, 10, 99, "purchase", 2., "").await,
        Err(Error::Warehouse)
    ));
    adjust(&pool, 1, 10, 0, "purchase", 2., "").await.unwrap();
    assert!(matches!(
        adjust(&pool, 1, 10, 4, "sale", -13., "").await,
        Err(Error::Insufficient)
    ));
    assert_eq!(store.levels(1, &[10]).await?[0].on_hand, 12.);
    assert!(store.levels(2, &[10]).await?.is_empty());
    let (items, count, value) = store.report(1, true, 100, 0).await?;
    assert_eq!((count, value, items[0].is_low_stock), (1, 24., true));
    let (items, count, value) = store.valuation(1, 100, 0).await?;
    assert_eq!(
        (count, value, items[0].category_name.as_str()),
        (1, 4., "Uncategorized")
    );
    let (items, count, value) = store.valuation(1, 100, 5).await?;
    assert_eq!((items.len(), count, value), (0, 1, 4.));
    let (items, count, value) = store.valuation(3, 100, 0).await?;
    assert_eq!((items.len(), count, value), (0, 0, 0.));
    assert_eq!(
        sqlx::query_as::<_, (i64, Option<i64>)>(
            "SELECT created_by,employee_id FROM stock_ledger WHERE channel='erp'"
        )
        .fetch_one(&pool)
        .await?,
        (1, None)
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM erp_inventory_transactions")
            .fetch_one(&pool)
            .await?,
        1
    );
    sqlx::query("INSERT INTO erp_warehouses VALUES(6,1,'Bakery',TRUE)")
        .execute(&pool)
        .await?;
    assert!(matches!(
        adjust(&pool, 1, 10, 0, "purchase", 2., "").await,
        Err(Error::Required)
    ));
    Ok(())
}
