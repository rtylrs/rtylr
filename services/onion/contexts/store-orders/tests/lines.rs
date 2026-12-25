use onion_store_orders::{
    application::StoreOrderRepository,
    domain::{StoreOrderError, StoreOrderInput, StoreOrderItemInput},
    infrastructure::SqlxStoreOrderRepository,
};

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn orders_price_their_lines_from_the_catalog_and_list_newest_first() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clean = "DELETE i FROM store_order_items i JOIN store_orders o ON o.id=i.order_id WHERE o.business_id IN (9201,9202);
         DELETE FROM store_orders WHERE business_id IN (9201,9202);
         DELETE FROM erp_products WHERE business_id IN (9201,9202);";
    sqlx::raw_sql(clean).execute(&pool).await?;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,sale_price,tax_rate,is_active,is_supply) VALUES
            (920121,9201,9201,'Tea',2.50,10,1,0),(920122,9201,9201,'Cake',4.00,0,1,0),
            (920123,9201,9201,'Old',1.00,0,0,0),(920124,9201,9201,'Flour',1.00,0,1,1),
            (920125,9202,9202,'Foreign',1.00,0,1,0);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxStoreOrderRepository::new(pool.clone());
    let line = |product_id, quantity| StoreOrderItemInput {
        product_id,
        quantity,
        name: "Custom".into(),
        price: 7.0,
        total: 7.0,
    };
    let order = |items| StoreOrderInput {
        items,
        ..Default::default()
    };
    // Repeated products stay separate lines, and lines without a product keep what was sent.
    let first = repository
        .create(
            9201,
            9201,
            order(vec![
                line(920122, 1),
                line(920121, 2),
                line(0, 1),
                line(920122, 3),
            ]),
        )
        .await
        .unwrap();
    let detail = repository.get_detail(9201, first).await.unwrap();
    assert_eq!(
        detail
            .items
            .iter()
            .map(|i| (i.product_id, i.name.as_str(), i.quantity, i.price, i.total))
            .collect::<Vec<_>>(),
        [
            (920122, "Cake", 1, 4.0, 4.0),
            (920121, "Tea", 2, 2.5, 5.0),
            (0, "Custom", 1, 7.0, 7.0),
            (920122, "Cake", 3, 4.0, 12.0),
        ]
    );
    assert_eq!(
        (detail.order.subtotal, detail.order.tax, detail.order.total),
        (21.0, 0.5, 21.5)
    );
    // The first line that cannot be sold decides the error.
    for product in [920123, 920124, 920125] {
        let error = repository
            .create(
                9201,
                9201,
                order(vec![line(920121, 1), line(product, 1), line(920121, 0)]),
            )
            .await
            .unwrap_err();
        assert_eq!(
            error,
            StoreOrderError::Other(format!("store order product {product} is unavailable"))
        );
    }
    let error = repository
        .create(9201, 9201, order(vec![line(920121, 0), line(920125, 1)]))
        .await
        .unwrap_err();
    assert_eq!(error, StoreOrderError::InvalidAmount);

    let second = repository.create(9201, 9201, order(vec![])).await.unwrap();
    let third = repository.create(9201, 9201, order(vec![])).await.unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "UPDATE store_orders SET created_at='2001-01-02 03:04:05' WHERE id IN ({first},{third});
         UPDATE store_orders SET created_at='2002-01-02 03:04:05' WHERE id={second};"
    )))
    .execute(&pool)
    .await?;
    let page = repository.list_paginated(9201, 10, 0).await.unwrap();
    assert_eq!(
        page.iter().map(|o| o.id).collect::<Vec<_>>(),
        [second, third, first]
    );
    assert_eq!(
        page[1].created_at.unwrap().to_string(),
        "2001-01-02 03:04:05"
    );
    assert_eq!(repository.count(9201).await.unwrap(), 3);
    assert_eq!(repository.count(9202).await.unwrap(), 0);
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
