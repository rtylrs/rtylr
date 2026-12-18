use super::*;
use crate::domain::build;

#[tokio::test]
#[ignore = "requires isolated MySQL"]
async fn offline_payment_carries_credit_and_excludes_other_tenants() -> Result<(), Error> {
    let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/statements").await?;
    sqlx::raw_sql(include_str!("fixtures.sql"))
        .execute(&pool)
        .await?;
    let ledger = Ledger(pool);
    let day = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    let page = build(ledger.accounts(1, 7, day, day).await?, true)?;
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].opening_balance, "5.00");
    assert_eq!(page[0].lines.len(), 1);
    assert_eq!(page[0].lines[0].amount, "-6.25");
    assert_eq!(page[0].closing_balance, "-1.25");
    sqlx::query("UPDATE pos_store_credit SET balance=3 WHERE business_id=1")
        .execute(&ledger.0)
        .await?;
    assert!(matches!(
        build(ledger.accounts(1, 7, day, day).await?, false),
        Err(Error::Mismatch)
    ));
    Ok(())
}
