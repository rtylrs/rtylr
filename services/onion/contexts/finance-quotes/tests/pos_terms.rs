use onion_finance_quotes::infrastructure::pos::{
    apply_charge_payload,
    payment::{apply, Payment},
};
use serde_json::json;
use sqlx::MySqlPool;

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn tab_terms_survive_replay_and_payments_follow_due_dates() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (business, other) = (9_602_011_i64, 9_602_012_i64);
    let clean = "DELETE FROM finance_payments WHERE business_id IN (9602011,9602012);
        DELETE FROM finance_customer_payments WHERE business_id IN (9602011,9602012);
        DELETE FROM finance_invoices WHERE business_id IN (9602011,9602012);
        DELETE FROM finance_invoice_sequences WHERE business_id IN (9602011,9602012);
        DELETE FROM finance_outbox WHERE business_id IN (9602011,9602012);
        DELETE FROM crm_customers WHERE business_id IN (9602011,9602012)";
    sqlx::raw_sql(clean).execute(&pool).await?;
    sqlx::raw_sql(
        "INSERT INTO crm_customers(id,owner_id,business_id,first_name) VALUES
        (9602011,9602011,9602011,'Local'), (9602012,9602012,9602012,'Other')",
    )
    .execute(&pool)
    .await?;

    let legacy = json!({"customer_id":business, "charged_on":"2028-02-01", "total":"5.00"});
    let mut charge = legacy.clone();
    charge["term_days"] = json!(365);
    apply_charge_payload(&pool, business, 1, &charge.to_string()).await?;
    apply_charge_payload(&pool, business, 2, &legacy.to_string()).await?;
    charge["charged_on"] = json!("2028-02-29");
    charge["term_days"] = json!(0);
    apply_charge_payload(&pool, business, 3, &charge.to_string()).await?;
    // A replay cannot reset terms, even if its payload differs.
    apply_charge_payload(&pool, business, 1, &charge.to_string()).await?;
    assert!(matches!(
        apply_charge_payload(&pool, other, 1, &charge.to_string()).await,
        Err(sqlx::Error::RowNotFound)
    ));
    charge["customer_id"] = json!(other);
    charge["term_days"] = json!(1);
    apply_charge_payload(&pool, other, 1, &charge.to_string()).await?;

    let unallocated = apply(
        &pool,
        Payment {
            business,
            customer: business,
            cents: 500,
            currency: "USD",
            method: "cash",
            reference: "tab-terms",
            day: chrono::NaiveDate::from_ymd_opt(2028, 2, 29).unwrap(),
            location: 0,
        },
    )
    .await?;
    assert_eq!(unallocated, 0);
    let rows: Vec<(i64, i64, String, String, String)> = sqlx::query_as(
        "SELECT business_id,source_id,CAST(issue_date AS CHAR),CAST(due_date AS CHAR),status
         FROM finance_invoices WHERE business_id IN (?,?) AND source_type='pos_order'
         ORDER BY business_id,source_id LIMIT 5",
    )
    .bind(business)
    .bind(other)
    .fetch_all(&pool)
    .await?;
    let row = |b, id, issued: &str, due: &str, status: &str| {
        (b, id, issued.into(), due.into(), status.into())
    };
    assert_eq!(
        rows,
        [
            row(business, 1, "2028-02-01", "2029-01-31", "sent"),
            row(business, 2, "2028-02-01", "2028-03-02", "sent"),
            row(business, 3, "2028-02-29", "2028-02-29", "paid"),
            row(other, 1, "2028-02-29", "2028-03-01", "sent"),
        ]
    );

    for invalid in [
        json!(null),
        json!(false),
        json!(-1),
        json!(1.0),
        json!(1.5),
        json!("30"),
        json!(366),
        json!(u64::MAX),
    ] {
        charge["term_days"] = invalid;
        assert!(
            matches!(
                apply_charge_payload(&pool, other, 2, &charge.to_string()).await,
                Err(sqlx::Error::Decode(_) | sqlx::Error::Protocol(_))
            ),
            "{charge}"
        );
    }
    charge["term_days"] = json!(1);
    for day in ["0999-12-31", "9999-12-31"] {
        charge["charged_on"] = json!(day);
        assert!(matches!(
            apply_charge_payload(&pool, other, 2, &charge.to_string()).await,
            Err(sqlx::Error::Protocol(_))
        ));
    }
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM finance_invoices WHERE business_id=?")
            .bind(other)
            .fetch_one(&pool)
            .await?;
    assert_eq!(count, 1);
    sqlx::raw_sql(clean).execute(&pool).await?;
    Ok(())
}
