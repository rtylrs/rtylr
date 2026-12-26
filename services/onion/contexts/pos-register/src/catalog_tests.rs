use crate::{domain::Page, infrastructure::Catalog};
use sqlx::mysql::MySqlPoolOptions;

async fn catalog(tables: &[&str]) -> Catalog {
    let pool = MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    for table in tables {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_{table} SELECT * FROM {table} LIMIT 0; ALTER TABLE test_{table} RENAME TO {table};"
        )))
        .execute(&pool)
        .await
        .unwrap();
    }
    Catalog(pool)
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn public_menu_respects_item_visibility_without_changing_the_register() -> sqlx::Result<()> {
    let catalog = catalog(&[
        "erp_products",
        "erp_categories",
        "erp_product_images",
        "stock_levels",
        "hub_menu_branch_items",
    ])
    .await;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,is_active,is_supply) VALUES
         (1,71,71,'Coffee',TRUE,FALSE),(2,71,71,'Internal',TRUE,FALSE),
         (3,71,71,'Tea',TRUE,FALSE),(4,71,71,'Milk',TRUE,TRUE),(5,71,71,'Retired',FALSE,FALSE);
         INSERT INTO hub_menu_branch_items(id,business_id,location_id,menu_item_id,is_visible,
             dietary_tags,allergens,media_urls,upsell_item_ids) VALUES
         (1,71,0,2,FALSE,'[]','[]','[]','[]'),(2,71,0,3,TRUE,'[]','[]','[]','[]'),
         (3,71,9,3,FALSE,'[]','[]','[]','[]'),(4,71,8,2,TRUE,'[]','[]','[]','[]'),
         (5,72,9,1,FALSE,'[]','[]','[]','[]'),(6,71,9,4,TRUE,'[]','[]','[]','[]');",
    )
    .execute(&catalog.0)
    .await?;
    let ids = |items: Vec<voxie_contracts::contracts::pos::menu_item::v1::types::MenuItem>| {
        items.into_iter().map(|item| item.id).collect::<Vec<_>>()
    };
    assert_eq!(ids(catalog.public_menu(71, 0).await?), [1, 3]);
    assert_eq!(ids(catalog.public_menu(71, 9).await?), [1]);
    assert_eq!(ids(catalog.public_menu(71, 8).await?), [1, 2, 3]);
    assert_eq!(ids(catalog.menu(71).await?), [1, 2, 3]);
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn menu_totals_stock_and_picks_the_cover_image_within_the_business() -> sqlx::Result<()> {
    let catalog = catalog(&[
        "erp_products",
        "erp_categories",
        "erp_product_images",
        "stock_levels",
    ])
    .await;
    sqlx::raw_sql(
        "INSERT INTO erp_categories(id,owner_id,business_id,name) VALUES(1,71,71,'Drinks'),(2,72,72,'Foreign');
         INSERT INTO erp_products(id,owner_id,business_id,category_id,name,stock_quantity,is_active,is_supply) VALUES
         (1,71,71,1,'Tea',9,TRUE,FALSE),(2,71,71,1,'Coffee',4,TRUE,FALSE),(3,71,71,2,'Cake',0,TRUE,FALSE),
         (4,71,71,1,'Beans',1,TRUE,TRUE),(5,71,71,1,'Retired',1,FALSE,FALSE),(6,72,72,2,'Other',1,TRUE,FALSE);
         INSERT INTO stock_levels(owner_id,business_id,location_id,product_id,on_hand) VALUES
         (71,71,1,1,2.5),(71,71,2,1,3),(72,72,1,2,50),(72,72,1,6,8);
         INSERT INTO erp_product_images(id,owner_id,business_id,product_id,url,position,is_primary) VALUES
         (1,71,71,1,'first',0,FALSE),(2,71,71,1,'cover',5,TRUE),(3,71,71,1,'later cover',6,TRUE),
         (4,71,71,2,'second',2,FALSE),(5,71,71,2,'same place',1,FALSE),(6,71,71,2,'tied',1,FALSE),
         (7,72,72,3,'foreign',0,TRUE);",
    )
    .execute(&catalog.0)
    .await?;
    let found = |items: Vec<voxie_contracts::contracts::pos::menu_item::v1::types::MenuItem>| {
        items
            .into_iter()
            .map(|i| (i.id, i.category, i.stock, i.image_url))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found(catalog.menu(71).await?),
        [
            (2, "Drinks".into(), 4.0, "same place".into()),
            (1, "Drinks".into(), 5.5, "cover".into()),
            (3, "Other".into(), 0.0, String::new()),
        ]
    );
    assert_eq!(
        found(catalog.menu(72).await?),
        [(6, "Foreign".into(), 8.0, String::new())]
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn menu_follows_the_business_category_order_with_uncategorised_last() -> sqlx::Result<()> {
    let catalog = catalog(&[
        "erp_products",
        "erp_categories",
        "erp_product_images",
        "stock_levels",
    ])
    .await;
    // Zebra and Apple were placed first and second; the two at 0 were never
    // placed and sort by name before them.
    sqlx::raw_sql(
        "INSERT INTO erp_categories(id,owner_id,business_id,name,position) VALUES
         (1,71,71,'Apple',2),(2,71,71,'Zebra',1),(3,71,71,'Mango',0),(4,71,71,'Kiwi',0);
         INSERT INTO erp_products(id,owner_id,business_id,category_id,name,is_active,is_supply) VALUES
         (1,71,71,NULL,'Loose',TRUE,FALSE),(2,71,71,1,'Apple pie',TRUE,FALSE),(3,71,71,2,'Zebra cake',TRUE,FALSE),
         (4,71,71,3,'Mango juice',TRUE,FALSE),(5,71,71,4,'Kiwi tart',TRUE,FALSE),(6,71,71,99,'Lost',TRUE,FALSE);",
    )
    .execute(&catalog.0)
    .await?;
    let names = catalog
        .menu(71)
        .await?
        .into_iter()
        .map(|item| item.name)
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "Kiwi tart",
            "Mango juice",
            "Zebra cake",
            "Apple pie",
            "Loose",
            "Lost"
        ]
    );
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn open_purchase_orders_keep_their_own_lines_in_order() -> sqlx::Result<()> {
    let catalog = catalog(&[
        "erp_products",
        "erp_purchase_orders",
        "erp_purchase_order_items",
    ])
    .await;
    sqlx::raw_sql(
        "INSERT INTO erp_products(id,owner_id,business_id,name,unit) VALUES(1,71,71,'Tea','kg'),(2,72,72,'Foreign','kg');
         INSERT INTO erp_purchase_orders(id,owner_id,business_id,supplier_id,po_number,status,expected_delivery,destination_location_id) VALUES
         (1,71,71,7,'late','sent',NULL,NULL),(2,71,71,7,'soon','approved','2026-01-02',3),(3,71,71,7,'empty','partial','2026-01-03',3),
         (4,71,71,7,'elsewhere','sent','2026-01-01',4),(5,71,71,8,'other supplier','sent',NULL,3),(6,72,72,7,'foreign','sent',NULL,3);
         INSERT INTO erp_purchase_order_items(id,purchase_order_id,product_id,quantity_ordered,quantity_received,unit_cost,total_cost) VALUES
         (11,2,2,4,1,1,1),(12,1,1,2,5,1,1),(13,2,1,1.5,NULL,1,1),(14,6,2,1,0,1,1);",
    )
    .execute(&catalog.0)
    .await?;
    sqlx::raw_sql(
        "INSERT INTO erp_purchase_order_items(id,purchase_order_id,product_id,quantity_ordered,unit_cost,total_cost)
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<502) SELECT 1000+i,1,1,1,1,1 FROM n",
    )
    .execute(&catalog.0)
    .await?;
    let page = |limit, offset| Page {
        business: 71,
        location: 3,
        party: 7,
        limit,
        offset,
    };
    let first = catalog.purchases(page(2, 0)).await?;
    assert!(first.has_more);
    let lines = |order: usize| {
        first.purchase_orders[order]
            .items
            .iter()
            .map(|i| {
                (
                    i.id,
                    i.product_name.as_str(),
                    i.quantity_ordered.as_str(),
                    i.quantity_received.as_str(),
                    i.quantity_expected.as_str(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(first.purchase_orders[0].po_number, "soon");
    assert_eq!(first.purchase_orders[0].expected_delivery, "2026-01-02");
    assert_eq!(
        lines(0),
        [
            (11, "", "4.000", "1.000", "3.000"),
            (13, "Tea", "1.500", "0.000", "1.500"),
        ]
    );
    assert_eq!(first.purchase_orders[1].po_number, "empty");
    assert!(lines(1).is_empty());
    let last = catalog.purchases(page(2, 2)).await?;
    assert!(!last.has_more);
    let items = &last.purchase_orders[0].items;
    assert_eq!((items.len(), items[0].id, items[499].id), (500, 12, 1499));
    assert_eq!(items[0].quantity_expected, "0.000");
    assert!(catalog
        .purchases(page(2, 9))
        .await?
        .purchase_orders
        .is_empty());
    Ok(())
}
