use onion_store_checkout::{
    application::CheckoutRepository, domain::CheckoutCreateInput,
    infrastructure::SqlxCheckoutRepository,
};

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn checkouts_price_their_lines_from_the_catalog() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clean = "DELETE FROM store_checkouts WHERE business_id IN (9301,9302);
         DELETE FROM erp_products WHERE business_id IN (9301,9302);";
    sqlx::raw_sql(clean).execute(&pool).await?;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,sale_price,tax_rate,is_active) VALUES
            (930121,9301,9301,'Tea',2.50,10,1),(930122,9301,9301,'Cake',4.00,0,1),
            (930123,9301,9301,'Old',1.00,0,0),(930124,9302,9302,'Foreign',1.00,0,1);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxCheckoutRepository::new(pool.clone());
    let cart = |items: &str| CheckoutCreateInput {
        items: items.into(),
        ..Default::default()
    };
    let id = repository
        .create(
            9301,
            9301,
            &cart(r#"[{"product_id":930122,"qty":1},{"product_id":930121,"quantity":2},{"product_id":930122,"quantity":3}]"#),
        )
        .await
        .unwrap();
    let (items, total): (String, String) = sqlx::query_as(
        "SELECT CAST(JSON_EXTRACT(items,'$[*].total') AS CHAR),CAST(total AS CHAR) FROM store_checkouts WHERE id=?",
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        (items.as_str(), total.as_str()),
        (r#"["4.00", "5.00", "12.00"]"#, "21.50")
    );
    for product in [930123, 930124] {
        let items = format!(
            r#"[{{"product_id":930121,"qty":1}},{{"product_id":{product},"qty":1}},{{"product_id":0}}]"#
        );
        assert_eq!(
            repository.create(9301, 9301, &cart(&items)).await,
            Err(format!(
                "load checkout product {product}: sql: no rows in result set"
            ))
        );
    }
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
