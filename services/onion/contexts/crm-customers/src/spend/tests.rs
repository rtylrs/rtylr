use super::*;

const CLEAR: &str = "DELETE FROM pos_refunds WHERE business_id IN (8891,8892,8893);
    DELETE FROM pos_orders WHERE business_id IN (8891,8892,8893);
    DELETE FROM pos_locations WHERE business_id IN (8891,8892,8893);
    DELETE FROM crm_customer_timeline WHERE business_id IN (8891,8892,8893);
    DELETE FROM crm_customer_capture_events WHERE business_id IN (8891,8892,8893);
    DELETE FROM crm_customers WHERE business_id IN (8891,8892,8893);
    DELETE FROM businesses WHERE id IN (8891,8892,8893);
    DELETE FROM users WHERE id=8891";

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
async fn a_paid_sale_counts_once_for_its_own_customer() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql(CLEAR).execute(&pool).await?;
    sqlx::raw_sql("INSERT INTO users(id,email,password_hash) VALUES(8891,'spend@example.test','');
        INSERT INTO businesses(id,owner_id,name,slug,currency) VALUES(8891,8891,'Spend 8891','spend-a',' USD'),(8892,8891,'Spend 8892','spend-b','LBP'),
            (8893,8891,'Spend 8893','spend-c',NULL);
        INSERT INTO crm_customers(id,owner_id,business_id,first_name,phone,total_spent,visit_count) VALUES
            (889101,8891,8891,'Ana','111',5,1),(889102,8891,8891,'Ben','222',NULL,NULL),
            (889103,8891,8891,'Cap',NULL,9999999999999990,1),(889201,8891,8892,'Other','111',0,0),
            (889202,8891,8892,'Dana',NULL,0,0),(889203,8891,8891,'Web','444',80,1),(889301,8891,8893,'Eve',NULL,0,0);
        INSERT INTO pos_locations(id,owner_id,business_id,name,currency) VALUES(889101,8891,8891,'Lira','LBP'),
            (889102,8891,8891,'Main','usd '),(889301,8891,8893,'Main','USD');
        INSERT INTO pos_orders(id,owner_id,business_id,order_number,customer_id,customer_phone,location_id,total) VALUES
            (889101,8891,8891,'ORD-1',889101,NULL,889102,20),(889102,8891,8891,'ORD-2',889102,NULL,889101,900000),
            (889103,8891,8891,'ORD-3',889101,' 111',NULL,40),(889104,8891,8891,'ORD-4',889201,NULL,NULL,50),
            (889105,8891,8891,'ORD-5',NULL,NULL,NULL,60),(889106,8891,8891,'ORD-6',889103,NULL,NULL,70),
            (889107,8891,8891,'ORD-7',889102,NULL,NULL,30),(889201,8891,8892,'ORD-8',889202,NULL,NULL,120000000),
            (889108,8891,8891,'ORD-9',889203,'999',NULL,80),(889301,8891,8893,'ORD-10',889301,NULL,889301,15);
        INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,metadata) VALUES
            (8891,8891,889203,'purchase','{\"order_id\":889108,\"amount\":80}'),(8891,8891,889101,'purchase','{\"order_id\":889102,\"amount\":1}');
        INSERT INTO pos_refunds(owner_id,business_id,order_id,amount) VALUES(8891,8891,889107,10),(8891,8892,889201,10000000)")
        .execute(&pool).await?;
    let subscriber = CustomerSpendSubscriber::new(
        pool.clone(),
        Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    );
    let send = |id: u64, business_id: i64, order: i64, kind: &str| {
        let event = Event {
            id,
            business_id,
            event_type: kind.into(),
            subject_type: "pos_order".into(),
            subject_id: order,
            occurred_at: chrono::Utc::now().naive_utc(),
            payload: "{}".into(),
            dedupe_key: String::new(),
        };
        let subscriber = &subscriber;
        async move { subscriber.dispatch_event(&event).await.unwrap() }
    };
    // The worker may deliver an event again after a failure elsewhere.
    for _ in 0..2 {
        for order in 889101..=889108_i64 {
            send(order.unsigned_abs(), 8891, order, "pos_order_paid").await;
        }
    }
    send(889120, 8892, 889101, "pos_order_paid").await;
    send(889121, 8891, 889101, "pos_order_refunded").await;
    send(889201, 8892, 889201, "pos_order_paid").await;
    send(889301, 8893, 889301, "pos_order_paid").await;
    let customers = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT id,CAST(total_spent AS CHAR),CAST(visit_count AS SIGNED) FROM crm_customers
        WHERE business_id IN (8891,8892,8893) ORDER BY id",
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        customers,
        [
            // 5 before and 20 sold. The menu order was counted at checkout.
            (889101, "25.00".to_string(), 2),
            // The lira sale is a visit only, the last one had 10 refunded before it was counted.
            (889102, "20.00".into(), 2),
            (889103, "9999999999999999.99".into(), 2),
            (889201, "0.00".into(), 0),
            // A lira business: 120 million sold, 10 million refunded before it was counted.
            (889202, "110000000.00".into(), 1),
            // Counted at checkout, with another phone on the order.
            (889203, "80.00".into(), 1),
            // A business without a currency sells in dollars.
            (889301, "15.00".into(), 1),
        ]
    );
    let applied: String = sqlx::query_scalar(
        "SELECT CAST(metadata->>'$.applied' AS CHAR) FROM crm_customer_timeline WHERE business_id=8891 AND customer_id=889103",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(applied, "9.99");
    sqlx::raw_sql(CLEAR).execute(&pool).await?;
    Ok(())
}
