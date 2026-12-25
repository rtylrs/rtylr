use crate::infrastructure::Store;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "isolated ERP schema"]
async fn inventory_matches_short_names_and_literal_sku_fragments() -> sqlx::Result<()> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/products").await?;
    let store = Store(pool.clone());
    sqlx::query(
        "INSERT INTO erp_products(owner_id,business_id,name,sku) VALUES
         (9441,9441,'JR Test Product 30Nov','JR-TST-3011'),
         (9441,9441,'Other JR',NULL),
         (9441,9441,'Coffee','AB_12'),
         (9442,9442,'JR Test Product 30Nov','JR-TST-3011')",
    )
    .execute(&pool)
    .await?;
    let first = store.list(9441, "jr", 0, 1, 1).await?;
    let second = store.list(9441, "jr", 0, 2, 1).await?;
    let fragment = store.list(9441, "r-TST-30", 0, 1, 50).await?;
    let exact = store.list(9441, "JR-TST-3011", 0, 1, 50).await?;
    let literal = store.list(9441, "_", 0, 1, 50).await?;
    sqlx::query("DELETE FROM erp_products WHERE business_id IN (9441,9442)")
        .execute(&pool)
        .await?;
    assert_eq!(first.total, 2);
    assert!(first.has_more);
    assert_eq!(first.products[0].sku, "JR-TST-3011");
    assert_eq!(second.products[0].name, "Other JR");
    assert!(!second.has_more);
    for result in [fragment, exact] {
        assert_eq!(result.total, 1);
        assert_eq!(result.products[0].sku, "JR-TST-3011");
    }
    assert_eq!(literal.total, 1);
    assert_eq!(literal.products[0].sku, "AB_12");
    Ok(())
}
