use onion_store_products::{
    application::StoreProductRepository, domain::StoreProductInput,
    infrastructure::SqlxStoreProductRepository,
};

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn product_images_keep_their_positions() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clean = "DELETE FROM erp_product_images WHERE business_id=9401;
         DELETE FROM store_products WHERE business_id=9401;
         DELETE FROM erp_products WHERE business_id=9401;";
    sqlx::raw_sql(clean).execute(&pool).await?;
    let repository = SqlxStoreProductRepository::new(pool.clone());
    let product = |images: &str| StoreProductInput {
        title: "Tea".into(),
        slug: "tea".into(),
        images: images.into(),
        ..Default::default()
    };
    let id = repository
        .create(
            9401,
            9401,
            &product(r#"[{"url":" a ","alt":"First"},{"url":" "},{"url":"c"}]"#),
        )
        .await
        .unwrap();
    let images = || {
        sqlx::query_as::<_, (String, Option<String>, i32, bool)>(
            "SELECT url,alt,position,is_primary FROM erp_product_images WHERE business_id=9401 ORDER BY id",
        )
        .fetch_all(&pool)
    };
    assert_eq!(
        images().await?,
        [
            ("a".into(), Some("First".into()), 0, true),
            ("c".into(), None, 2, false)
        ]
    );
    repository.update(9401, id, &product("[]")).await.unwrap();
    assert!(images().await?.is_empty());
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
