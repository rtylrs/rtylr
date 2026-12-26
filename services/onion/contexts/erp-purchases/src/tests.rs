use crate::{
    domain::{Actor, Error},
    infrastructure::Store,
    wire::*,
};
#[tokio::test]
#[ignore = "isolated purchase database"]
async fn partial_receipts_are_cumulative_and_audited() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/purchasing").await?;
    sqlx::raw_sql(include_str!(
        "../../pos-orders/src/infrastructure/delivery/fixtures.sql"
    ))
    .execute(&pool)
    .await?;
    sqlx::raw_sql("CREATE TABLE erp_suppliers(id BIGINT,business_id BIGINT);
    INSERT INTO erp_suppliers VALUES(2,1),(3,2);
    CREATE TABLE businesses(id BIGINT PRIMARY KEY,currency CHAR(3));
    INSERT INTO businesses VALUES(1,'USD'),(2,'USD');
    CREATE TABLE erp_purchase_orders(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,supplier_id BIGINT,po_number TEXT,status TEXT,subtotal DECIMAL(12,2),tax_amount DECIMAL(12,2),total DECIMAL(12,2),expected_delivery DATE,received_at TIMESTAMP NULL,notes TEXT,created_by BIGINT,created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,updated_at TIMESTAMP NULL,last_edited_by BIGINT NULL);
    CREATE TABLE erp_purchase_order_items(id BIGINT PRIMARY KEY AUTO_INCREMENT,purchase_order_id BIGINT,product_id BIGINT,quantity_ordered DECIMAL(10,3),quantity_received DECIMAL(10,3),unit_cost DECIMAL(10,2),total_cost DECIMAL(10,2));
    CREATE TABLE erp_purchase_order_receipts(id BIGINT PRIMARY KEY AUTO_INCREMENT,owner_id BIGINT,business_id BIGINT,purchase_order_id BIGINT,received_by BIGINT);
    CREATE TABLE erp_inventory_transactions(owner_id BIGINT,business_id BIGINT,product_id BIGINT,type TEXT,quantity_change DECIMAL(14,3),quantity_before DECIMAL(14,3),quantity_after DECIMAL(14,3),reference_id BIGINT,reference_type TEXT,created_by BIGINT,notes TEXT);
    CREATE TABLE erp_outbox(id BIGINT AUTO_INCREMENT PRIMARY KEY,business_id BIGINT,event_type TEXT,subject_type TEXT,subject_id BIGINT,payload JSON,dedupe_key VARCHAR(191) UNIQUE,occurred_at DATETIME);").execute(&pool).await?;
    sqlx::raw_sql(include_str!(
        "../../../internal/modules/organization/sql/schema/shared/zz_business_currencies.sql"
    ))
    .execute(&pool)
    .await?;
    sqlx::raw_sql(include_str!(
        "../../../internal/modules/organization/sql/schema/shared/zz_business_exchange_rates.sql"
    ))
    .execute(&pool)
    .await?;
    sqlx::raw_sql(
        "ALTER TABLE erp_purchase_orders ADD destination_location_id BIGINT NULL;
         ALTER TABLE inventory_cost_layers MODIFY unit_cost DECIMAL(18,6) NOT NULL;
         INSERT INTO erp_purchase_orders(id,owner_id,business_id,supplier_id,po_number,status,subtotal,total)
           VALUES(42,11,1,2,'OLD','received',12.34,12.34);
         INSERT INTO erp_purchase_order_items(purchase_order_id,product_id,quantity_ordered,quantity_received,unit_cost,total_cost)
           VALUES(42,10,1,1,12.34,12.34);
         INSERT INTO business_currencies(business_id,code,minor_units,created_by)
           VALUES(1,'LBP',2,11),(2,'EUR',2,12),(1,'EUR',2,11),(1,'GBP',2,11),(1,'CAD',2,11);
         UPDATE business_currencies SET removed_at=NOW() WHERE code='CAD';
         INSERT INTO business_exchange_rates(business_id,code,manual_rate,auto_rate)
           VALUES(1,'LBP',89500,90000),(2,'EUR',1,NULL),(1,'GBP',0,2),(1,'CAD',1,NULL);",
    )
        .execute(&pool)
        .await?;
    for _ in 0..2 {
        sqlx::raw_sql(include_str!(
            "../../../internal/modules/erp/sql/migration_20261226_purchase_order_currency.sql"
        ))
        .execute(&pool)
        .await?;
    }
    let store = Store(pool.clone());
    let legacy = store.get(1, 42).await.unwrap();
    assert_eq!(legacy.currency, None);
    assert_eq!((legacy.total, legacy.items[0].unit_cost), (12.34, 12.34));
    assert_eq!(
        sqlx::query_scalar::<_, f64>("SELECT CAST(exchange_rate AS DOUBLE) FROM erp_purchase_orders WHERE id=42")
            .fetch_one(&pool)
            .await?,
        1.
    );
    let actor = Actor {
        business: 1,
        id: 11,
        ip: "",
    };
    let reviewer = Actor {
        business: 1,
        id: 12,
        ip: "",
    };
    let line = |cost| CreatePurchaseOrderItemRequest {
        product_id: Some(10),
        quantity_ordered: 2.,
        unit_cost: cost,
    };
    let mut input = CreatePurchaseOrderRequest {
        supplier_id: Some(3),
        po_number: "PO1".into(),
        currency: Some("USD".into()),
        tax_amount: 1.,
        expected_delivery: "2027-01-01".into(),
        notes: String::new(),
        items: vec![line(2.), line(4.)],
    };
    assert!(matches!(
        store.create(&actor, input.clone()).await,
        Err(Error::Reference)
    ));
    input.supplier_id = Some(2);
    let id = store.create(&actor, input).await.unwrap();
    assert!(matches!(store.get(2, id).await, Err(Error::Missing)));
    let order = store.get(1, id).await.unwrap();
    assert_eq!(order.total, 13.);
    assert_eq!(order.currency.as_deref(), Some("USD"));
    assert_eq!(store.list(1, "draft", 1, 1).await?.purchase_orders.len(), 1);
    let approve = UpdatePurchaseOrderStatusBody {
        status: "approved".into(),
        ..Default::default()
    };
    assert!(matches!(
        store.change(&actor, id, approve.clone(), true).await,
        Err(Error::SelfApproval)
    ));
    store.change(&reviewer, id, approve, true).await.unwrap();
    let receive = |qty| UpdatePurchaseOrderStatusBody {
        status: "received".into(),
        warehouse_id: Some(4),
        items: order
            .items
            .iter()
            .map(|i| PurchaseOrderItem {
                id: i.id,
                quantity_ordered: 99.,
                quantity_received: qty,
                ..Default::default()
            })
            .collect(),
    };
    assert!(matches!(
        store.change(&actor, id, receive(4.), false).await,
        Err(Error::Quantity(_))
    ));
    store.change(&actor, id, receive(1.), false).await.unwrap();
    assert_eq!(store.get(1, id).await.unwrap().status, "partial");
    assert!(matches!(
        store.change(&actor, id, receive(0.), false).await,
        Err(Error::Quantity(_))
    ));
    let (one, two) = tokio::join!(
        store.change(&actor, id, receive(2.), false),
        store.change(&actor, id, receive(2.), false)
    );
    assert!(matches!(
        (one, two),
        (Ok(()), Err(Error::Received)) | (Err(Error::Received), Ok(()))
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM erp_outbox")
            .fetch_one(&pool)
            .await?,
        4
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM inventory_cost_layers WHERE unit_cost=3 AND quantity_remaining=2"
        )
        .fetch_one(&pool)
        .await?,
        2
    );
    assert_eq!(
        sqlx::query_scalar::<_, f64>(
            "SELECT CAST(on_hand AS DOUBLE) FROM stock_levels WHERE product_id=10"
        )
        .fetch_one(&pool)
        .await?,
        14.
    );
    let mut second = CreatePurchaseOrderRequest {
        supplier_id: Some(2),
        po_number: "PO2".into(),
        expected_delivery: "2027-01-01".into(),
        items: vec![line(2.), line(4.)],
        ..Default::default()
    };
    second.items[1].product_id = Some(999);
    assert!(matches!(
        store.create(&actor, second.clone()).await,
        Err(Error::Reference)
    ));
    second.items[1].product_id = Some(10);
    let id = store.create(&actor, second).await.unwrap();
    let items = store.get(1, id).await.unwrap().items;
    assert_eq!((items[0].total_cost, items[1].total_cost), (4., 8.));
    let received = |id, quantity_received| PurchaseOrderItem {
        id,
        quantity_received,
        ..Default::default()
    };
    let body = UpdatePurchaseOrderStatusBody {
        status: "received".into(),
        warehouse_id: Some(4),
        items: vec![received(items[1].id, 1.5), received(items[0].id, 0.5)],
    };
    store.change(&actor, id, body, false).await.unwrap();
    let items = store.get(1, id).await.unwrap().items;
    assert_eq!(
        (items[0].quantity_received, items[1].quantity_received),
        (0.5, 1.5)
    );
    let mut foreign = CreatePurchaseOrderRequest {
        supplier_id: Some(2),
        po_number: "PO3".into(),
        currency: Some("EUR".into()),
        expected_delivery: "2027-01-01".into(),
        items: vec![line(100000.05)],
        ..Default::default()
    };
    sqlx::raw_sql(include_str!(
        "../../../internal/modules/organization/sql/schema/shared/feature_support.sql"
    ))
    .execute(&pool)
    .await?;
    sqlx::query("INSERT INTO feature_flags(feature_key,enabled,rollout_percentage) VALUES('app.erp.purchaseCurrency',1,100)")
        .execute(&pool)
        .await?;
    // EUR only has another business's quote; GBP has an invalid override; CAD was removed.
    for code in ["EUR", "GBP", "CAD", "US", "usd", "ZZZ"] {
        foreign.currency = Some(code.into());
        assert!(matches!(
            store.create(&actor, foreign.clone()).await,
            Err(Error::Invalid)
        ));
    }
    sqlx::query("INSERT INTO business_exchange_rates(business_id,code,auto_rate) VALUES(1,'EUR',0.8)")
        .execute(&pool)
        .await?;
    foreign.currency = Some("EUR".into());
    foreign.po_number = "AUTO".into();
    let automatic = store.create(&actor, foreign.clone()).await.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, f64>("SELECT CAST(exchange_rate AS DOUBLE) FROM erp_purchase_orders WHERE id=?")
            .bind(automatic)
            .fetch_one(&pool)
            .await?,
        0.8
    );
    foreign.po_number = "PO3".into();
    foreign.currency = Some("LBP".into());
    let id = store.create(&actor, foreign).await.unwrap();
    let order = store.get(1, id).await.unwrap();
    assert_eq!(order.currency.as_deref(), Some("LBP"));
    assert_eq!(order.total, 200000.10);
    assert!(matches!(store.get(2, id).await, Err(Error::Missing)));
    sqlx::query("UPDATE business_exchange_rates SET manual_rate=95000 WHERE business_id=1")
        .execute(&pool)
        .await?;
    let item = order.items[0].id;
    let mut tx = pool.begin().await?;
    let receipt = crate::infrastructure::receive_at_till(
        &mut tx, &actor, id, 4, Some(2), &[(item, 10, 1.)],
    )
    .await
    .unwrap();
    assert_eq!(receipt.lines[&item], (10, 100000.05 / 89500.));
    tx.rollback().await?;
    let part = |qty| UpdatePurchaseOrderStatusBody {
        status: "received".into(),
        warehouse_id: Some(4),
        items: vec![received(item, qty)],
    };
    store.change(&actor, id, part(1.), false).await.unwrap();
    assert_eq!(store.get(1, id).await.unwrap().status, "partial");
    sqlx::query("DELETE FROM business_exchange_rates WHERE business_id=1 AND code='LBP'")
        .execute(&pool)
        .await?;
    store.change(&actor, id, part(2.), false).await.unwrap();
    let received = store.list(1, "received", 1, 100).await.unwrap();
    let row = received.purchase_orders.iter().find(|p| p.id == id).unwrap();
    assert_eq!((row.currency.as_deref(), row.total), (Some("LBP"), 200000.10));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM inventory_cost_layers WHERE unit_cost=1.117319 AND quantity_remaining=1"
        )
        .fetch_one(&pool)
        .await?,
        2
    );
    Ok(())
}
