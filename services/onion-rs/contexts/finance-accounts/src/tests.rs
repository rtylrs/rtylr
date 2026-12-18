use crate::{infrastructure::Store, wire::UpdateAccountBody};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn bank_account_sorting_and_ownership() -> sqlx::Result<()> {
    use crate::{bank::*, domain::bank_input};
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?);
    let mut input = CreateBankAccountRequest {
        name: " Till ".into(),
        account_type: "cash".into(),
        last_four: "001x".into(),
        currency: " usd ".into(),
        balance: Some(12.34),
        ..Default::default()
    };
    assert!(bank_input(input.clone()).is_err());
    input.last_four = "0012".into();
    let (bank, cents) = bank_input(input).unwrap();
    let id = s.add_bank(1, &bank, cents).await?;
    assert!(matches!(s.bank(2, id).await, Err(sqlx::Error::RowNotFound)));
    let second = s.add_bank(1, &bank, cents).await?;
    let (rows, total) = s
        .banks(
            1,
            &ListBankAccountsRequest {
                page: 1,
                limit: 1,
                sort_by: "balance".into(),
                sort_dir: "DESC".into(),
            },
        )
        .await?;
    assert_eq!(total, 2);
    assert_eq!(rows[0].id, second);
    assert_eq!(rows[0].currency, "USD");
    assert_eq!(rows[0].last_four, "0012");
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn concurrent_postings_preserve_precision_and_tenant_boundaries() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?;
    let s = Store(pool.clone());
    sqlx::raw_sql("INSERT INTO finance_expenses(owner_id,business_id,description,amount,currency,expense_date,status,source_type) VALUES
    (2,1,'Fuel',1.125,'KWD','2026-01-01','approved',NULL),
    (2,1,'Already posted',2,'KWD','2026-01-01','approved','pos_register_entry'),
    (2,1,'Pending',3,'KWD','2026-01-01','pending',NULL),
    (2,2,'Foreign',5,'KWD','2026-01-01','approved',NULL);
    INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,issue_date,due_date) VALUES(8,2,1,'T8','Example','2026-01-01','2026-01-02');
    INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method) VALUES(2,1,8,8.25,'KWD','2026-01-01','card')").execute(&pool).await?;
    let (a, b) = tokio::join!(s.sync(1), s.sync(1));
    let (a, b) = (a?, b?);
    assert!(a || b);
    assert!(!s.sync(1).await?);
    let rows = s.list(1, 50, 0).await?;
    assert_eq!(rows.len(), 4);
    let balance = |code: &str| {
        rows.iter()
            .find(|a| a.code == code)
            .unwrap()
            .current_balance
    };
    assert_eq!(balance("1000"), -1.125);
    assert_eq!(balance("1010"), 8.25);
    assert_eq!(balance("4000"), 8.25);
    assert_eq!(balance("6000"), 1.125);
    assert!(s.list(2, 50, 0).await?.is_empty());
    use crate::{domain::validate, journal::JournalLine};
    let mut lines = [
        JournalLine {
            account_id: rows[0].id,
            debit: 10.,
            ..Default::default()
        },
        JournalLine {
            account_id: rows[1].id,
            credit: 9.996,
            ..Default::default()
        },
    ];
    assert!(validate(&lines).is_err());
    lines[1].credit = 9.99;
    assert!(validate(&lines).is_err());
    lines[1].credit = 10.;
    let postings = validate(&lines).unwrap();
    assert!(matches!(
        s.draft(2, 7, "2026-01-02", "Foreign", &postings).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let draft = s.draft(1, 7, "2026-01-02", "Transfer", &postings).await?;
    let entry = s.entries(1, Some(draft), 1, 0).await?.remove(0);
    assert_eq!(entry.status, "draft");
    assert_eq!(entry.lines[0].account_name, "Cash");
    assert_eq!(entry.lines[1].credit, 10.);
    assert!(s.entries(2, Some(draft), 1, 0).await?.is_empty());
    assert_eq!(s.list(1, 50, 0).await?[0].current_balance, -1.125);
    let input = UpdateAccountBody {
        name: " Float ".into(),
        r#type: "asset".into(),
        balance: 10.,
        ..Default::default()
    };
    let id = s.save(1, None, input.clone()).await?;
    assert!(matches!(
        s.save(1, Some(id), input).await,
        Err(sqlx::Error::RowNotFound)
    ));
    assert!(matches!(
        s.delete(2, id).await,
        Err(sqlx::Error::RowNotFound)
    ));
    sqlx::query("UPDATE finance_accounts SET parent_id=? WHERE id=?")
        .bind(rows[0].id)
        .bind(id)
        .execute(&pool)
        .await?;
    assert_eq!(s.chart(1).await?[0].children[0].name, "Float");
    s.delete(1, rows[0].id).await?;
    assert!(s.chart(1).await?.iter().any(|n| n.id == id));
    Ok(())
}
