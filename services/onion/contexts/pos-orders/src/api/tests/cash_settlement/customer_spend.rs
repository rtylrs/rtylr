use super::*;

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_refund_comes_off_the_spend_of_a_counted_sale_once() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let session = open_session(&pool, business).await?;
    let counted = order(&pool, business, Some(session), true).await?;
    let uncounted = order(&pool, business, Some(session), true).await?;
    let customer = i64::try_from(
        sqlx::query("INSERT INTO crm_customers(owner_id,business_id,first_name,total_spent) VALUES(?,?,'Ana',50)")
            .bind(business).bind(business).execute(&pool).await?.last_insert_id(),
    )
    .unwrap();
    sqlx::query("UPDATE pos_orders SET customer_id=? WHERE business_id=?")
        .bind(customer)
        .bind(business)
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata)
        VALUES(?,?,?,'purchase','x',JSON_OBJECT('order_id',?,'amount',CAST(20 AS DECIMAL(18,2))))")
        .bind(business).bind(business).bind(customer).bind(counted).execute(&pool).await?;
    let repo = SqlOrders(pool.clone());
    let gate = Gate::new("test", Arc::new(NoAccess));
    let user = cashier(business, "owner");
    for (id, amount, key) in [
        (counted, 5., "first"),
        // The till sends a lost answer again with the same key.
        (counted, 5., "first"),
        (uncounted, 7., "second"),
    ] {
        let change = Change {
            business,
            user: &user,
            id,
            gate: &gate,
            token: "",
            edit: Reversal {
                reason: "returned".into(),
                note: String::new(),
                refund: Some(Refund {
                    amount,
                    approval: "",
                    key: Some(format!("{business}-{key}")),
                }),
                scope: onion_platform::auth::PosLocationScope::BusinessWide,
                own: true,
            },
        };
        assert!(matches!(repo.reverse(change).await, Ok(Some(_))));
    }
    let spent: String = sqlx::query_scalar(
        "SELECT CAST(total_spent AS CHAR) FROM crm_customers WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(customer)
    .fetch_one(&pool)
    .await?;
    assert_eq!(spent, "45.00");
    for table in [
        "pos_refunds",
        "pos_audit_log",
        "pos_outbox",
        "pos_orders",
        "pos_sessions",
        "crm_customer_timeline",
        "crm_customers",
    ] {
        sqlx::query(&format!("DELETE FROM {table} WHERE business_id=?"))
            .bind(business)
            .execute(&pool)
            .await?;
    }
    Ok(())
}
