use crate::{
    domain::Edit,
    infrastructure::{writes::Error, Store},
    wire::*,
};
use onion_platform::auth::AuthUser;
use serde_json::json;

mod search;

/// The Portal leaves out what was not changed, so such a body must be read and not refused.
#[test]
fn product_edits_read_a_body_with_only_a_name_and_a_sku() {
    let sent = r#"{"name":"A","sku":"B"}"#;
    let body: UpdateProductBody = serde_json::from_str(sent).unwrap();
    assert!(body.validate().is_ok());
    let edit = Edit {
        body,
        present: serde_json::from_str(sent).unwrap(),
    };
    let saved = edit.merge(Product {
        name: "Old".into(),
        sale_price: 4.75,
        stock_quantity: 2.5,
        ..Default::default()
    });
    assert_eq!(
        (saved.name.as_str(), saved.sale_price, saved.stock_quantity),
        ("A", 4.75, 2.5)
    );
}

#[tokio::test]
#[ignore = "isolated ERP schema"]
async fn product_edits_preserve_omitted_fields_and_sync_explicit_stock() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/products").await?;
    let s = Store(pool.clone());
    let u = AuthUser {
        user_id: 7,
        business_id: 1,
        ..Default::default()
    };
    let mut f = CreateProductRequest {
        name: "Cinnamon".into(),
        sku: "SP1".into(),
        barcode: "007".into(),
        image_url: "image.png".into(),
        track_inventory: true,
        is_active: true,
        is_supply: Some(true),
        stock_quantity: 2.5,
        cost_price: 2.,
        sale_price: 4.75,
        compare_at_price: 6.5,
        tax_rate: 11.25,
        weight: 0.125,
        length: 10.5,
        width: 20.25,
        height: 30.75,
        lead_time_days: 4,
        low_stock_threshold: 3.,
        category_id: Some(99),
        ..Default::default()
    };
    assert!(matches!(
        s.create(1, &u, f.clone()).await,
        Err(Error::Reference)
    ));
    f.category_id = None;
    let id = s.create(1, &u, f).await.unwrap();
    assert!(matches!(
        s.get(2, Some(id), None).await,
        Err(sqlx::Error::RowNotFound)
    ));
    assert_eq!(s.get(1, None, Some("007")).await?.stock_quantity, 2.5);
    assert_eq!(s.dashboard(1).await?.inventory_value, 5.);
    assert_eq!(s.reorder(1).await?.suggestions[0].suggested_quantity, 6.);
    let edit = |present| Edit {
        body: UpdateProductBody {
            name: "Spice".into(),
            sku: "SP1".into(),
            ..Default::default()
        },
        present,
    };
    s.modify(1, &u, id, Some(edit(json!({"name":"Spice","sku":"SP1"}))))
        .await
        .unwrap();
    let p = s.get(1, Some(id), None).await?;
    assert!(p.is_supply && p.track_inventory);
    assert_eq!(p.stock_quantity, 2.5);
    assert_eq!(
        (p.cost_price, p.sale_price, p.compare_at_price, p.tax_rate),
        (2., 4.75, 6.5, 11.25)
    );
    assert_eq!(
        (p.weight, p.length, p.width, p.height, p.lead_time_days),
        (0.125, 10.5, 20.25, 30.75, 4)
    );
    assert_eq!(
        s.list(1, "SP1", 0, 1, 50).await?.products[0].image_url,
        "image.png"
    );
    s.modify(
        1,
        &u,
        id,
        Some(edit(
            json!({"name":"Spice","sku":"SP1","image_url":"","stock_quantity":0,"sale_price":0}),
        )),
    )
    .await
    .unwrap();
    // A 0 that was sent is a new value, and it leaves the other amounts alone.
    let p = s.get(1, Some(id), None).await?;
    assert_eq!((p.cost_price, p.sale_price, p.tax_rate), (2., 0., 11.25));
    let results = s.list(1, "", 0, 1, 50).await?;
    assert_eq!(results.products[0].stock_quantity, 0.);
    assert!(results.products[0].image_url.is_empty());
    assert!(matches!(
        s.modify(2, &u, id, None).await,
        Err(Error::Missing)
    ));
    s.modify(1, &u, id, None).await.unwrap();
    sqlx::raw_sql(
        "INSERT INTO erp_categories(id,owner_id,business_id,name) VALUES (81,3,3,'Tea'),(82,3,3,'Cake'),(83,4,4,'Foreign');
         INSERT INTO erp_products(owner_id,business_id,name,category_id,is_active) VALUES
            (3,3,'a',81,1),(3,3,'b',81,1),(3,3,'c',81,1),(3,3,'d',82,1),(3,3,'e',82,0),
            (3,3,'f',NULL,1),(3,3,'g',83,1),(3,3,'g',999,1),(3,3,'g',999,1),(4,4,'h',81,1);",
    )
    .execute(&pool)
    .await?;
    // Products without a category of their own business count together as uncategorized.
    let top = s.dashboard(3).await?.top_categories;
    assert_eq!(
        top.iter()
            .map(|c| (c.name.as_str(), c.product_count))
            .collect::<Vec<_>>(),
        [("Uncategorized", 4), ("Tea", 3), ("Cake", 1)]
    );
    let page = s.list(3, "", 0, 2, 7).await?;
    assert_eq!(
        (page.products.len(), page.total, page.has_more),
        (2, 9, false)
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM erp_outbox WHERE business_id=1 AND subject_type='product'"
        )
        .fetch_one(&pool)
        .await?,
        4
    );
    Ok(())
}

/// A category delete locks the category, uncategorises its products, then
/// deletes it. A product write takes the category in shared mode before its own
/// row, so it waits for the delete instead of pointing at the deleted category,
/// and the two never lock in opposite orders.
#[tokio::test]
#[ignore = "isolated ERP schema"]
async fn product_writes_wait_for_a_category_being_deleted() -> sqlx::Result<()> {
    let url = std::env::var("ERP_PRODUCTS_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306/products".into());
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await?;
    let u = AuthUser {
        user_id: 7,
        business_id: 5,
        ..Default::default()
    };
    sqlx::raw_sql(
        "DELETE FROM erp_products WHERE business_id=5;
         DELETE FROM erp_categories WHERE business_id=5;
         INSERT INTO erp_categories(id,owner_id,business_id,name) VALUES (91,5,5,'Juice'),(92,5,5,'Soup'),(93,5,5,'Salad'),(94,5,5,'Bowls'),(95,5,5,'Bread');",
    )
    .execute(&pool)
    .await?;
    let kept = Store(pool.clone())
        .create(
            5,
            &u,
            CreateProductRequest {
                name: "Lentil".into(),
                is_active: true,
                category_id: Some(92),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let wait = || tokio::time::sleep(std::time::Duration::from_millis(500));
    async fn delete_category(
        pool: &sqlx::MySqlPool,
        id: i64,
    ) -> sqlx::Result<sqlx::Transaction<'static, sqlx::MySql>> {
        let mut tx = pool.begin().await?;
        sqlx::query("SELECT id FROM erp_categories WHERE business_id=5 AND id=? FOR UPDATE")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        Ok(tx)
    }
    async fn finish_delete(
        mut tx: sqlx::Transaction<'static, sqlx::MySql>,
        id: i64,
    ) -> sqlx::Result<()> {
        sqlx::query(
            "UPDATE erp_products SET category_id=NULL WHERE business_id=5 AND category_id=?",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM erp_categories WHERE business_id=5 AND id=?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    // A new product in the category waits, then is refused once it is gone.
    let deleting = delete_category(&pool, 91).await?;
    let creating = {
        let (pool, u) = (pool.clone(), u.clone());
        tokio::spawn(async move {
            Store(pool)
                .create(
                    5,
                    &u,
                    CreateProductRequest {
                        name: "Orange".into(),
                        is_active: true,
                        category_id: Some(91),
                        ..Default::default()
                    },
                )
                .await
        })
    };
    wait().await;
    assert!(
        !creating.is_finished(),
        "a product was saved into a category being deleted"
    );
    finish_delete(deleting, 91).await?;
    assert!(matches!(creating.await.unwrap(), Err(Error::Reference)));

    // An edit that keeps the category waits on the category before locking the
    // product, so the delete can still uncategorise that product.
    let deleting = delete_category(&pool, 92).await?;
    let editing = {
        let (pool, u) = (pool.clone(), u.clone());
        tokio::spawn(async move {
            let edit = Edit {
                body: UpdateProductBody {
                    name: "Red lentil".into(),
                    ..Default::default()
                },
                present: json!({"name":"Red lentil"}),
            };
            Store(pool).modify(5, &u, kept, Some(edit)).await
        })
    };
    wait().await;
    assert!(
        !editing.is_finished(),
        "a product was edited while its category was being deleted"
    );
    finish_delete(deleting, 92).await?;
    editing.await.unwrap().unwrap();
    let (name, category): (String, Option<i64>) = sqlx::query_as(
        "SELECT name, CAST(category_id AS SIGNED) FROM erp_products WHERE business_id=5 AND id=?",
    )
    .bind(kept)
    .fetch_one(&pool)
    .await?;
    assert_eq!((name.as_str(), category), ("Red lentil", None));
    // An edit moving a product out of the category being deleted, and a
    // product delete, also wait on that category instead of deadlocking with it.
    let new_product = |name: &str, category: i64| {
        let (pool, u, name) = (pool.clone(), u.clone(), name.to_string());
        async move {
            Store(pool)
                .create(
                    5,
                    &u,
                    CreateProductRequest {
                        name,
                        is_active: true,
                        category_id: Some(category),
                        ..Default::default()
                    },
                )
                .await
                .unwrap()
        }
    };
    let moving = new_product("Greek", 93).await;
    let deleting = delete_category(&pool, 93).await?;
    let editing = {
        let (pool, u) = (pool.clone(), u.clone());
        tokio::spawn(async move {
            let edit = Edit {
                body: UpdateProductBody {
                    category_id: Some(94),
                    ..Default::default()
                },
                present: json!({"category_id":94}),
            };
            Store(pool).modify(5, &u, moving, Some(edit)).await
        })
    };
    wait().await;
    assert!(
        !editing.is_finished(),
        "a product left a category while it was being deleted"
    );
    finish_delete(deleting, 93).await?;
    editing.await.unwrap().unwrap();
    let category: Option<i64> =
        sqlx::query_scalar("SELECT CAST(category_id AS SIGNED) FROM erp_products WHERE id=?")
            .bind(moving)
            .fetch_one(&pool)
            .await?;
    assert_eq!(category, Some(94));

    let removed = new_product("Rye", 95).await;
    let deleting = delete_category(&pool, 95).await?;
    let removing = {
        let (pool, u) = (pool.clone(), u.clone());
        tokio::spawn(async move { Store(pool).modify(5, &u, removed, None).await })
    };
    wait().await;
    assert!(
        !removing.is_finished(),
        "a product was deleted while its category was being deleted"
    );
    finish_delete(deleting, 95).await?;
    removing.await.unwrap().unwrap();

    let dangling: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM erp_products p LEFT JOIN erp_categories c ON c.id=p.category_id \
         WHERE p.business_id=5 AND p.category_id IS NOT NULL AND c.id IS NULL",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(dangling, 0);
    Ok(())
}
