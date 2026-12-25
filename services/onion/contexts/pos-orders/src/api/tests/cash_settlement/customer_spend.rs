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

/// An order of 20 for a customer who already spent 50, with these purchase rows for it.
async fn counted_sale(pool: &MySqlPool, rows: &[&str]) -> sqlx::Result<(i64, i64)> {
    let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
    let session = open_session(pool, business).await?;
    let id = order(pool, business, Some(session), true).await?;
    let customer = sqlx::query("INSERT INTO crm_customers(owner_id,business_id,first_name,total_spent) VALUES(?,?,'Ana',50)")
        .bind(business).bind(business).execute(pool).await?.last_insert_id();
    sqlx::query("UPDATE pos_orders SET customer_id=? WHERE business_id=?")
        .bind(customer)
        .bind(business)
        .execute(pool)
        .await?;
    for row in rows {
        sqlx::query(
            "INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,metadata)
            VALUES(?,?,?,'purchase',JSON_SET(?,'$.order_id',?))",
        )
        .bind(business)
        .bind(business)
        .bind(customer)
        .bind(*row)
        .bind(id)
        .execute(pool)
        .await?;
    }
    Ok((business, id))
}

async fn refund(pool: &MySqlPool, business: i64, id: i64, amount: f64) {
    let gate = Gate::new("test", Arc::new(NoAccess));
    let change = Change {
        business,
        user: &cashier(business, "owner"),
        id,
        gate: &gate,
        token: "",
        edit: Reversal {
            reason: "returned".into(),
            note: String::new(),
            refund: Some(Refund {
                amount,
                approval: "",
                key: None,
            }),
            scope: onion_platform::auth::PosLocationScope::BusinessWide,
        },
    };
    let refunded = SqlOrders(pool.clone()).reverse(change).await;
    assert!(matches!(refunded, Ok(Some(_))));
}

async fn spent(pool: &MySqlPool, business: i64) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT CAST(total_spent AS CHAR) FROM crm_customers WHERE business_id=?")
        .bind(business)
        .fetch_one(pool)
        .await
}

async fn clear(pool: &MySqlPool, business: i64) -> sqlx::Result<()> {
    for table in [
        "pos_refunds",
        "pos_audit_log",
        "pos_outbox",
        "pos_orders",
        "pos_sessions",
        "pos_order_sequences",
        "crm_customer_timeline",
        "crm_customer_capture_events",
        "crm_customers",
    ] {
        sqlx::query(&format!("DELETE FROM {table} WHERE business_id=?"))
            .bind(business)
            .execute(pool)
            .await?;
    }
    sqlx::query("DELETE FROM businesses WHERE id=?")
        .bind(business)
        .execute(pool)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_refund_takes_off_no_more_than_the_sale_added() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let full = r#"{"amount":20}"#;
    for (rows, paid, steps) in [
        // Only 9 of the 20 fitted under the limit: the first 11 come off the rest.
        (
            &[r#"{"amount":20,"applied":9}"#][..],
            20,
            &[(5., "50.00"), (8., "48.00"), (7., "41.00")][..],
        ),
        // More was paid than the order's total, and all of it goes back.
        (&[full][..], 25, &[(10., "40.00"), (15., "30.00")][..]),
        // Two customers who were merged both had this sale.
        (&[full, full][..], 20, &[(20., "30.00")][..]),
        // A sale in another currency was a visit only.
        (
            &[r#"{"amount":0,"applied":0}"#][..],
            20,
            &[(20., "50.00")][..],
        ),
        (&[][..], 20, &[(20., "50.00")][..]),
    ] {
        let (business, id) = counted_sale(&pool, rows).await?;
        sqlx::query("UPDATE pos_orders SET amount_paid=? WHERE business_id=?")
            .bind(paid)
            .bind(business)
            .execute(&pool)
            .await?;
        for (amount, left) in steps {
            refund(&pool, business, id, *amount).await;
            assert_eq!(spent(&pool, business).await?, *left, "{rows:?} {amount}");
        }
        clear(&pool, business).await?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "requires migrated MySQL"]
async fn a_menu_order_counts_once_when_the_till_attaches_the_guest() -> sqlx::Result<()> {
    use onion_platform::eventbus::{Event, EventSubscriber};
    use voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let repo = SqlOrders(pool.clone());
    let worker = onion_crm_customers::spend::CustomerSpendSubscriber::new(
        pool.clone(),
        Arc::new(onion_platform::backplane::Backplane::from_env().unwrap()),
    );
    // Only an email, another phone for the stamps, and a phone with a space that is typed in.
    // The last guest is known already, without any spend or visits yet.
    for (phone, loyalty, agreed, known) in [
        ("", None, true, false),
        ("+9611000001", Some("+9611000002"), true, false),
        ("+9611000001 ", None, true, false),
        ("+9611000001 ", None, false, false),
        ("", None, true, true),
    ] {
        let business = i64::try_from(uuid::Uuid::new_v4().as_u128() >> 66).unwrap() + 1000000;
        sqlx::query("INSERT INTO businesses(id,owner_id,name,currency) VALUES(?,?,'Menu','USD')")
            .bind(business)
            .bind(business)
            .execute(&pool)
            .await?;
        if known {
            sqlx::query("INSERT INTO crm_customers(owner_id,business_id,first_name,email,total_spent,visit_count) VALUES(?,?,'Ana','ana@example.test',NULL,NULL)")
                .bind(business).bind(business).execute(&pool).await?;
        }
        let request = CreatePublicOrderRequest {
            owner_id: business,
            customer_name: "Ana".into(),
            customer_email: "ana@example.test".into(),
            customer_phone: phone.into(),
            loyalty_phone: loyalty.map(String::from),
            crm_opt_in: Some(agreed),
            marketing_opt_in: Some(true),
            ..Default::default()
        };
        let line = crate::domain::PricedLine {
            menu_item_id: 1,
            name: "Coffee".into(),
            price: 20.,
            tax_rate: 0.,
            quantity: 1.,
            notes: Default::default(),
        };
        let sale = crate::domain::PublicSale {
            request: &request,
            lines: vec![line],
        };
        let (id, _) = repo.insert_public(&sale).await.ok().unwrap();
        repo.after_checkout(&sale, id).await;
        let counted = if agreed { "20.00" } else { "0.00" };
        assert_eq!(
            spent(&pool, business).await?,
            counted,
            "{phone:?} at checkout"
        );

        // Paid at the till, for the same guest.
        sqlx::query("UPDATE pos_orders o JOIN crm_customers c ON c.business_id=o.business_id
            SET o.customer_id=c.id,o.status='paid',o.payment_status='paid',o.amount_paid=20 WHERE o.business_id=?")
            .bind(business).execute(&pool).await?;
        let event = Event {
            id: business.unsigned_abs(),
            business_id: business,
            event_type: "pos_order_paid".into(),
            subject_type: "pos_order".into(),
            subject_id: id,
            occurred_at: chrono::Utc::now().naive_utc(),
            payload: "{}".into(),
            dedupe_key: String::new(),
        };
        worker.dispatch_event(&event).await.unwrap();
        let visits: i64 = sqlx::query_scalar(
            "SELECT CAST(visit_count AS SIGNED) FROM crm_customers WHERE business_id=?",
        )
        .bind(business)
        .fetch_one(&pool)
        .await?;
        let paid = (spent(&pool, business).await?, visits);
        assert_eq!(paid, (counted.to_string(), i64::from(agreed)), "{phone:?}");

        open_session(&pool, business).await?;
        refund(&pool, business, id, 20.).await;
        assert_eq!(spent(&pool, business).await?, "0.00", "{phone:?} refunded");
        clear(&pool, business).await?;
    }
    Ok(())
}
