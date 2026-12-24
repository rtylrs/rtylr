use super::*;
use serde_json::json;

async fn fact(pool: &MySqlPool, kind: &str, payload: serde_json::Value) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES(1,?,'pos_order',8,?,?,NOW())").bind(kind).bind(payload.to_string()).bind(format!("{kind}:pos_order:8")).execute(pool).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires the isolated settlement MySQL container"]
async fn replay_and_refund_preserve_original_stock_and_invoice() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_SETTLEMENT_DATABASE_URL")
        .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306/settlement".into());
    let pool = MySqlPool::connect(&url).await?;
    sqlx::raw_sql(include_str!("fixtures.sql"))
        .execute(&pool)
        .await?;
    let sale = json!({"branch_id":3,"items":[{"product_id":9,"quantity":2.0}]});
    fact(&pool, PAID, sale.clone()).await?;
    fact(
        &pool,
        ACCOUNT,
        json!({"customer_id":42,"order_number":"ORD-8","currency":"USD","charged_on":"2026-12-18","term_days":14,
        "subtotal":"12.00","discount_amount":"2.00","tax_amount":"1.00","total":"11.00",
        "lines":[{"description":"test","quantity":"2","unit_price":"6.00","total":"12.00"}]}),
    )
    .await?;
    // Only the other tenant has this customer. Inventory still commits independently.
    assert!(deliver(&pool, 1, 8).await.is_err());
    let count = |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool);
    assert_eq!(count("SELECT COUNT(*) FROM finance_invoices").await?, 0);
    assert_eq!(
        count("SELECT COUNT(*) FROM pos_outbox WHERE relayed_at IS NULL").await?,
        1
    );
    assert_eq!(
        count(
            "SELECT COUNT(*) FROM stock_levels WHERE business_id=1 AND product_id=10 AND on_hand=7"
        )
        .await?,
        1
    );
    sqlx::raw_sql(
        "INSERT INTO crm_customers(business_id,id,first_name,last_name) VALUES(1,42,'Local','Customer');
        UPDATE pos_outbox SET payload=JSON_SET(payload,'$.term_days',NULL) WHERE business_id=1 AND subject_id=8 AND relayed_at IS NULL;",
    )
    .execute(&pool)
    .await?;
    assert!(matches!(
        deliver(&pool, 1, 8).await,
        Err(sqlx::Error::Decode(_))
    ));
    assert_eq!(count("SELECT COUNT(*) FROM finance_invoices").await?, 0);
    assert_eq!(
        count("SELECT COUNT(*) FROM pos_outbox WHERE relayed_at IS NULL").await?,
        1
    );
    sqlx::raw_sql(
        "UPDATE pos_outbox SET payload=JSON_SET(payload,'$.term_days',14) WHERE business_id=1 AND subject_id=8 AND relayed_at IS NULL;
        UPDATE pos_outbox SET relayed_at=NULL; UPDATE erp_recipe_lines SET quantity=9;",
    )
    .execute(&pool)
    .await?;
    tokio::try_join!(deliver(&pool, 1, 8), deliver(&pool, 1, 8))?;
    assert_eq!(count("SELECT COUNT(*) FROM finance_invoices WHERE client_name='Local Customer' AND amount_due=11 AND due_date='2027-01-01'").await?,1);
    assert_eq!(
        count("SELECT COUNT(*) FROM finance_invoice_items").await?,
        1
    );
    // The sale on account is numbered with the prefix saved in Finance settings.
    assert_eq!(
        count("SELECT COUNT(*) FROM finance_invoices WHERE invoice_number='TSC-2026-0001'").await?,
        1
    );
    assert_eq!(count("SELECT COUNT(*) FROM finance_outbox").await?, 1);
    fact(&pool, RETURN, sale).await?;
    deliver(&pool, 1, 8).await?;
    sqlx::query("UPDATE pos_outbox SET relayed_at=NULL")
        .execute(&pool)
        .await?;
    deliver(&pool, 1, 8).await?;
    assert_eq!(count("SELECT COUNT(*) FROM stock_ledger").await?, 2);
    assert_eq!(count("SELECT COUNT(*) FROM stock_levels WHERE business_id=1 AND product_id=10 AND on_hand=10").await?,1);
    assert_eq!(
        count("SELECT COUNT(*) FROM platform_events WHERE dedupe_key LIKE 'pos:%'").await?,
        3
    );
    assert_eq!(count("SELECT COUNT(*) FROM finance_invoices").await?, 1);
    Ok(())
}
