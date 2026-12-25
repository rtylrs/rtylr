use super::*;
use crate::domain::cash::Payment;
use onion_platform::auth::PosLocationScope;

async fn pay(pool: &MySqlPool, business: i64, order_id: i64) -> Result<Settlement, Failure> {
    let payment = Payment {
        order_id,
        payment_method: "on_account".into(),
        amount_paid: Some(5.0),
        ..Default::default()
    };
    let scope = PosLocationScope::Restricted(vec![1]);
    settle(
        pool,
        business,
        business,
        PaymentRequest::Standard(&payment, &scope),
    )
    .await
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn register_tab_terms_are_fixed_at_settlement_and_survive_retries() -> sqlx::Result<()> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMPORARY TABLE fixture LIKE pos_business_settings;
        ALTER TABLE fixture RENAME TO pos_business_settings;",
    )
    .execute(&pool)
    .await?;
    let business = i64::from(uuid::Uuid::new_v4().as_fields().0) + 1000000;
    let other = business + 1;
    sqlx::query("INSERT INTO businesses(id,owner_id,name) VALUES (?,?,UUID()),(?,?,UUID())")
        .bind(business)
        .bind(business)
        .bind(other)
        .bind(other)
        .execute(&pool)
        .await?;
    let order = |b: i64| {
        sqlx::query("INSERT INTO pos_orders(owner_id,business_id,location_id,order_number,customer_id,total,subtotal)
            VALUES (?,?,1,UUID(),?,5,5)")
            .bind(b).bind(b).bind(b).execute(&pool)
    };
    let first = i64::try_from(order(business).await?.last_insert_id()).unwrap();
    assert!(matches!(
        pay(&pool, business, first).await,
        Ok(Settlement::Recorded(None))
    ));
    sqlx::query(
        "INSERT INTO pos_business_settings(business_id,features,tab_term_days)
        VALUES (?,JSON_OBJECT(),NULL),(?,JSON_OBJECT(),365)",
    )
    .bind(business)
    .bind(other)
    .execute(&pool)
    .await?;
    let second = i64::try_from(order(business).await?.last_insert_id()).unwrap();
    assert!(matches!(
        pay(&pool, business, second).await,
        Ok(Settlement::Recorded(None))
    ));
    sqlx::query("UPDATE pos_business_settings SET tab_term_days=0 WHERE business_id=?")
        .bind(business)
        .execute(&pool)
        .await?;
    let today = i64::try_from(order(business).await?.last_insert_id()).unwrap();
    let year = i64::try_from(order(other).await?.last_insert_id()).unwrap();
    assert!(matches!(
        pay(&pool, business, today).await,
        Ok(Settlement::Recorded(None))
    ));
    assert!(matches!(
        pay(&pool, other, year).await,
        Ok(Settlement::Recorded(None))
    ));
    // No customer exists yet. The failed invoice delivery must remain retryable.
    assert!(super::super::delivery::deliver(&pool, business, today)
        .await
        .is_err());
    sqlx::query("UPDATE pos_business_settings SET tab_term_days=7 WHERE business_id IN (?,?)")
        .bind(business)
        .bind(other)
        .execute(&pool)
        .await?;
    assert!(matches!(
        pay(&pool, business, today).await,
        Err(Failure::Conflict(_))
    ));
    sqlx::query("INSERT INTO crm_customers(id,owner_id,business_id,first_name) VALUES (?,?,?,'Local'),(?,?,?,'Other')")
        .bind(business).bind(business).bind(business).bind(other).bind(other).bind(other).execute(&pool).await?;
    for (b, id, days) in [
        (business, first, 30),
        (business, second, 30),
        (business, today, 0),
        (other, year, 365),
    ] {
        let payload: serde_json::Value = sqlx::query_scalar("SELECT payload FROM pos_outbox
            WHERE business_id=? AND subject_id=? AND event_type='pos_order_charged_to_account' AND relayed_at IS NULL LIMIT 1")
            .bind(b).bind(id).fetch_one(&pool).await?;
        assert_eq!(payload["term_days"], days);
        super::super::delivery::deliver(&pool, b, id).await?;
        super::super::delivery::deliver(&pool, b, id).await?;
        let due: i64 = sqlx::query_scalar(
            "SELECT CAST(DATEDIFF(due_date,issue_date) AS SIGNED)
            FROM finance_invoices WHERE business_id=? AND source_type='pos_order' AND source_id=?",
        )
        .bind(b)
        .bind(id)
        .fetch_one(&pool)
        .await?;
        assert_eq!(due, days);
    }

    // 120,000,000.00 overflowed decimal(10,2) on the order and its invoice.
    let lira = i64::try_from(order(other).await?.last_insert_id()).unwrap();
    sqlx::query("UPDATE pos_orders SET total=120000000,subtotal=120000000 WHERE id=?")
        .bind(lira)
        .execute(&pool)
        .await?;
    assert!(matches!(
        pay(&pool, other, lira).await,
        Ok(Settlement::Recorded(None))
    ));
    super::super::delivery::deliver(&pool, other, lira).await?;
    let owed: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT business_id,CAST(total AS CHAR),CAST(amount_due AS CHAR)
        FROM finance_invoices WHERE source_type='pos_order' AND source_id=?",
    )
    .bind(lira)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        owed,
        [(other, "120000000.00".into(), "120000000.00".into())]
    );

    // A failed settings read must roll back both paid state and inventory work.
    sqlx::raw_sql(
        "DROP TEMPORARY TABLE pos_business_settings;
        CREATE TEMPORARY TABLE pos_business_settings(business_id BIGINT)",
    )
    .execute(&pool)
    .await?;
    let blocked = i64::try_from(order(business).await?.last_insert_id()).unwrap();
    assert!(matches!(
        pay(&pool, business, blocked).await,
        Err(Failure::Internal)
    ));
    let untouched: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pos_orders o WHERE o.business_id=? AND o.id=?
        AND payment_status='unpaid' AND paid_at IS NULL
        AND NOT EXISTS (SELECT 1 FROM pos_outbox f WHERE f.business_id=o.business_id AND f.subject_id=o.id)")
        .bind(business).bind(blocked).fetch_one(&pool).await?;
    assert_eq!(untouched, 1);

    for table in [
        "finance_outbox",
        "finance_invoices",
        "finance_invoice_sequences",
        "platform_events",
        "stock_pos_sales",
        "pos_outbox",
        "pos_orders",
        "crm_customers",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE business_id IN (?,?)"
        )))
        .bind(business)
        .bind(other)
        .execute(&pool)
        .await?;
    }
    sqlx::query("DELETE FROM businesses WHERE id IN (?,?)")
        .bind(business)
        .bind(other)
        .execute(&pool)
        .await?;
    Ok(())
}
