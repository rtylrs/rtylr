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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn open_invoices_and_bills_read_two_and_three_decimals() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").unwrap();
    sqlx::raw_sql(
        "DROP DATABASE IF EXISTS threedecimalregister; CREATE DATABASE threedecimalregister;
        CREATE TABLE threedecimalregister.finance_invoices LIKE finance_invoices;
        CREATE TABLE threedecimalregister.finance_bills LIKE finance_bills;
        INSERT INTO threedecimalregister.finance_invoices(owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,amount_due) VALUES
        (1,1,8,'1','A','sent','2026-01-01','2026-01-01',100),(2,2,8,'1','B','sent','2026-01-01','2026-01-01',7);
        INSERT INTO threedecimalregister.finance_bills(owner_id,business_id,supplier_id,amount,due_date,status) VALUES(1,1,8,100,'2026-01-01','pending')",
    )
    .execute(&sqlx::MySqlPool::connect(&url).await?)
    .await?;
    let options: sqlx::mysql::MySqlConnectOptions = url.parse()?;
    let catalog =
        Catalog(sqlx::MySqlPool::connect_with(options.database("threedecimalregister")).await?);
    let page = || Page {
        business: 1,
        location: 0,
        party: 8,
        limit: 10,
        offset: 0,
    };
    for scale in [2, 3] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE finance_invoices MODIFY amount_due decimal(19,{scale}); ALTER TABLE finance_bills MODIFY amount decimal(19,{scale}) NOT NULL"
        )))
        .execute(&catalog.0)
        .await?;
        let open = catalog.invoices(page()).await?.invoices;
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].amount_due, "100.00");
        assert_eq!(catalog.bills(page()).await?.bills[0].amount_owed, "100.00");
    }
    sqlx::raw_sql(
        "UPDATE finance_invoices SET amount_due=1.235; UPDATE finance_bills SET amount=1.235",
    )
    .execute(&catalog.0)
    .await?;
    assert_eq!(
        catalog.invoices(page()).await?.invoices[0].amount_due,
        "1.235"
    );
    assert_eq!(catalog.bills(page()).await?.bills[0].amount_owed, "1.235");
    sqlx::raw_sql("DROP DATABASE threedecimalregister")
        .execute(&catalog.0)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn a_late_invoice_is_past_its_date_and_a_bill_keeps_its_status() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (b, other) = (9_606_001_i64, 9_606_002_i64);
    let clean = format!("DELETE FROM finance_invoices WHERE business_id IN ({b},{other}); DELETE FROM finance_bills WHERE business_id IN ({b},{other})");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,amount_due) VALUES
        ({b},{b},8,'late','A','sent','2026-01-01','2026-01-01',5),
        ({b},{b},8,'marked','A','overdue','2026-01-01','2999-01-01',5),
        ({b},{b},8,'settled','A','overdue','2026-01-01','2026-01-01',0),
        ({other},{other},8,'other','B','sent','2026-01-01','2026-01-01',5);
        INSERT INTO finance_bills(owner_id,business_id,supplier_id,amount,due_date,status) VALUES
        ({b},{b},8,5,'2026-01-01','pending'),({b},{b},8,5,'2999-01-01','overdue'),({b},{b},8,5,'2999-01-02','pending')")))
        .execute(&pool).await?;
    let catalog = Catalog(pool.clone());
    let page = || Page {
        business: b,
        location: 0,
        party: 8,
        limit: 10,
        offset: 0,
    };
    let invoices = catalog.invoices(page()).await?.invoices;
    let invoices: Vec<_> = invoices
        .iter()
        .map(|i| (i.invoice_number.as_str(), i.overdue))
        .collect();
    assert_eq!(invoices, [("late", true), ("marked", false)]);
    let bills = catalog.bills(page()).await?.bills;
    let bills: Vec<_> = bills.iter().map(|bill| bill.overdue).collect();
    assert_eq!(bills, [true, true, false]);
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}
