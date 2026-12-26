use crate::{domain::Page, infrastructure::Catalog};
use onion_erp_stock_transfers::{
    domain::{StockAction, StockChange},
    infrastructure::pos::{record, StockError},
};

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn recipe_waste_and_transfers_share_levels_and_ledger() -> sqlx::Result<()> {
    let catalog =
        Catalog(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/stocktest").await?);
    sqlx::raw_sql(include_str!(
        "../../pos-orders/src/infrastructure/delivery/fixtures.sql"
    ))
    .execute(&catalog.0)
    .await?;
    // The movement list reads what kind of stock use a line came from.
    sqlx::raw_sql(include_str!(
        "../../../internal/modules/erp/sql/schema/erp/zz_pos_stock_uses.sql"
    ))
    .execute(&catalog.0)
    .await?;
    sqlx::raw_sql("ALTER TABLE erp_products ADD is_active BOOLEAN DEFAULT TRUE, ADD name TEXT, ADD sku TEXT, ADD unit TEXT, ADD low_stock_threshold INT, ADD reorder_quantity INT, ADD updated_at TIMESTAMP NULL;
    ALTER TABLE stock_levels ADD reorder_point INT, ADD reorder_quantity INT, ADD updated_at TIMESTAMP NULL;
    ALTER TABLE stock_ledger ADD created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP;
    UPDATE erp_products SET name='Ingredient',low_stock_threshold=5;
    INSERT INTO erp_products(id,business_id,track_inventory,name) VALUES(9,1,FALSE,'Recipe');
    INSERT INTO pos_locations VALUES(6,1,'Other',7);
    INSERT INTO erp_warehouses VALUES(7,1,'Other',TRUE);
    INSERT INTO stock_locations VALUES(8,1,1,'warehouse','erp_warehouses',7,'Other',TRUE,FALSE);").execute(&catalog.0).await?;
    let apply = |action, product, quantity| {
        record(
            &catalog.0,
            1,
            StockChange {
                action,
                product,
                quantity,
                branch: 3,
                note: "test".into(),
                employee: 12,
            },
        )
    };
    apply(StockAction::Waste, 9, 2.0).await.unwrap();
    assert_eq!(catalog.inventory(1, 3, false).await?[0].quantity, 7.0);
    assert!(catalog.inventory(1, 3, true).await?.is_empty());
    assert_eq!(
        apply(StockAction::Transfer(6), 10, 8.0).await,
        Err(StockError::Insufficient)
    );
    let incoming = apply(StockAction::Transfer(6), 10, 2.0).await.unwrap();
    let low = catalog.inventory(1, 3, true).await?;
    assert_eq!((low[0].current_qty, low[0].unit.as_str()), (5.0, "units"));
    let rows = catalog.movements(1, 6, 10).await?;
    assert_eq!(
        (rows.len(), rows[0].id, rows[0].employee_id),
        (1, incoming, Some(12))
    );
    assert_eq!(
        rows[0].reference_id,
        Some(catalog.movements(1, 3, 10).await?[0].id)
    );
    assert!(catalog.movements(2, 6, 10).await?.is_empty());
    Ok(())
}
use voxie_contracts::contracts::pos::customer::v1::types::Customer;

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn search_scopes_contacts_and_products_and_matches_literal_wildcards() -> sqlx::Result<()> {
    let catalog =
        Catalog(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/pickers").await?);
    sqlx::raw_sql("CREATE TABLE crm_customers(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,first_name VARCHAR(255),last_name VARCHAR(255),email VARCHAR(255),phone VARCHAR(50),tags JSON,loyalty_tier TEXT,is_active BOOLEAN,loyalty_points INT,consent JSON,FULLTEXT(first_name,last_name,email,phone));
    CREATE TABLE erp_products(id BIGINT,business_id BIGINT,name TEXT,sku TEXT,unit TEXT,is_supply BOOLEAN,is_active BOOLEAN);
    INSERT INTO erp_products VALUES(1,1,'A_1',NULL,NULL,0,1),(2,1,'B','B_1',NULL,1,1),(3,2,'A_1',NULL,NULL,1,1),(4,1,'A_1',NULL,NULL,1,0),(5,1,'AA1',NULL,NULL,1,1);").execute(&catalog.0).await?;
    let contact = Customer {
        first_name: "Dalia".into(),
        last_name: "Saleh".into(),
        ..Default::default()
    };
    let local = catalog.create_contact(1, 10, &contact, false).await?;
    let other = catalog.create_contact(2, 11, &contact, true).await?;
    let agreed: Vec<(i64, bool)> = sqlx::query_as(
        "SELECT id,COALESCE(consent->'$.marketing'=TRUE,FALSE) FROM crm_customers ORDER BY id",
    )
    .fetch_all(&catalog.0)
    .await?;
    assert_eq!(agreed, [(local, false), (other, true)]);
    for term in ["", "Dal Sal", "alia"] {
        let rows = catalog.contacts(1, term).await?;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (rows[0].id, rows[0].loyalty_points, rows[0].phone.as_str()),
            (local, Some(0), "")
        );
    }
    let page = |offset| Page {
        business: 1,
        location: 2,
        party: 0,
        limit: 1,
        offset,
    };
    let first = catalog.products(page(0), "_1", false).await?;
    assert!(first.has_more);
    assert_eq!(first.products[0].id, 2);
    let second = catalog.products(page(1), "_1", false).await?;
    assert!(!second.has_more);
    assert_eq!(second.products[0].id, 1);
    Ok(())
}
