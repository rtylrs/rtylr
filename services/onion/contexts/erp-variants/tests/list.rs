use onion_erp_variants::{domain::VariantError, infrastructure::SqlxVariantRepository};
use sqlx::mysql::MySqlPoolOptions;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn variants_page_by_name_within_the_business() -> sqlx::Result<()> {
    let pool = MySqlPoolOptions::new()
        .max_connections(2)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    // The page and its count read on separate connections, so the rows have to be committed.
    let clean = "DELETE FROM erp_product_variants WHERE business_id IN (9101,9102);
         DELETE FROM erp_products WHERE business_id IN (9101,9102);";
    sqlx::raw_sql(clean).execute(&pool).await?;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name) VALUES (910121,9101,9101,'Tea'),(910122,9101,9101,'Milk');
         INSERT INTO erp_product_variants(id,owner_id,business_id,product_id,name,created_at) VALUES
            (910131,9101,9101,910121,'Large','2001-01-02 03:04:05'),(910132,9101,9101,910121,'Small',NULL),
            (910133,9101,9101,910122,'Large',NULL),(910134,9102,9102,910121,'Other',NULL);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxVariantRepository::new(pool.clone());
    for (product, limit, offset, expected, more, total) in [
        (0, 2, 0, vec![910131, 910133], true, 3),
        (0, 2, 2, vec![910132], false, 3),
        (910121, 5, 0, vec![910131, 910132], false, 2),
        (0, 2, 9, vec![], false, 3),
    ] {
        let (variants, has_more, count) = repository
            .list_variants_page(9101, product, limit, offset)
            .await
            .unwrap();
        assert_eq!(variants.iter().map(|v| v.id).collect::<Vec<_>>(), expected);
        assert_eq!((has_more, count), (more, total));
    }
    let first = &repository.list_variants(9101, 910121).await.unwrap()[0];
    assert_eq!(first.created_at.unwrap().to_string(), "2001-01-02 03:04:05");
    assert!(matches!(
        repository.list_variants(9102, 910121).await,
        Err(VariantError::ProductNotFound)
    ));
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
