use crate::{domain::Page, infrastructure::Catalog};
use voxie_contracts::contracts::pos::customer::v1::types::Customer;

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn search_scopes_contacts_and_products_and_matches_literal_wildcards() -> sqlx::Result<()> {
    let catalog =
        Catalog(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/pickers").await?);
    sqlx::raw_sql("CREATE TABLE crm_customers(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,first_name VARCHAR(255),last_name VARCHAR(255),email VARCHAR(255),phone VARCHAR(50),tags JSON,loyalty_tier TEXT,is_active BOOLEAN,loyalty_points INT,FULLTEXT(first_name,last_name,email,phone));
    CREATE TABLE erp_products(id BIGINT,business_id BIGINT,name TEXT,sku TEXT,unit TEXT,is_supply BOOLEAN,is_active BOOLEAN);
    INSERT INTO erp_products VALUES(1,1,'A_1',NULL,NULL,0,1),(2,1,'B','B_1',NULL,1,1),(3,2,'A_1',NULL,NULL,1,1),(4,1,'A_1',NULL,NULL,1,0),(5,1,'AA1',NULL,NULL,1,1);").execute(&catalog.0).await?;
    let contact = Customer {
        first_name: "Dalia".into(),
        last_name: "Saleh".into(),
        ..Default::default()
    };
    let local = catalog.create_contact(1, 10, &contact).await?;
    catalog.create_contact(2, 11, &contact).await?;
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
    let first = catalog.products(page(0), "_1").await?;
    assert!(first.has_more);
    assert_eq!(first.products[0].id, 2);
    let second = catalog.products(page(1), "_1").await?;
    assert!(!second.has_more);
    assert_eq!(second.products[0].id, 1);
    Ok(())
}
