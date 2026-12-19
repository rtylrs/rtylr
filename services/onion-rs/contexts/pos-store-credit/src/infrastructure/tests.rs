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
    use crate::domain::{Deposit, DepositError};
    let deposit = |reference, amount| Deposit {
        customer: 8,
        currency: "usd",
        amount,
        reference,
        register_entry: 10,
        location: 1,
        recorded_by: 4,
        note: "",
    };
    let retry = || ledger.deposit(1, deposit("pos-register-10", "5"));
    let (a, b) = tokio::join!(retry(), retry());
    let receipt = a.unwrap();
    assert_eq!(receipt, b.unwrap());
    assert_eq!(receipt.balance, "5.00");
    let next = ledger
        .deposit(
            1,
            Deposit {
                register_entry: 11,
                ..deposit("pos-register-11", "2")
            },
        )
        .await
        .unwrap();
    assert_eq!(next.balance, "7.00");
    assert_eq!(retry().await.unwrap(), receipt);
    assert_eq!(
        ledger.deposit(1, deposit("pos-register-10", "6")).await,
        Err(DepositError::ReferenceReused)
    );
    assert_eq!(
        ledger.deposit(2, deposit("pos-register-10", "5")).await,
        Err(DepositError::Missing)
    );
    for _ in 0..2 {
        assert!(ledger.apply_register_entry(1, 12).await.unwrap().is_none());
    }
    let statuses: Vec<String> =
        sqlx::query_scalar("SELECT status FROM finance_invoices WHERE customer_id=8 ORDER BY id")
            .fetch_all(&ledger.0)
            .await?;
    assert_eq!(statuses, ["partial", "paid"]);
    let excess = ledger.apply_register_entry(1, 13).await.unwrap().unwrap();
    assert_eq!(excess.amount, "2.00");
    assert_eq!(excess.balance, "9.00");
    assert!(ledger.apply_register_entry(1, 13).await.unwrap().is_none());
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
