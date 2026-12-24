use crate::{infrastructure::Store, wire::UpdateAccountBody};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn feeds_sync_once_and_reserve_each_target_once() -> sqlx::Result<()> {
    use crate::domain::feeds::MatchError;
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?;
    let s = Store(pool.clone());
    sqlx::raw_sql("INSERT INTO finance_bank_accounts(owner_id,business_id,name,balance,is_connected) VALUES(9,9,'Bank',11,TRUE);
        INSERT INTO finance_bank_feeds(id,owner_id,business_id,bank_account_id,amount_minor_units,currency,occurred_at,external_id)
        SELECT 9,9,9,id,-230,'USD','2026-01-03','a' FROM finance_bank_accounts WHERE business_id=9;
        INSERT INTO finance_bank_feeds(id,owner_id,business_id,bank_account_id,amount_minor_units,currency,occurred_at,external_id)
        SELECT 10,9,9,id,100,'EUR','2026-01-03','b' FROM finance_bank_accounts WHERE business_id=9;
        INSERT INTO finance_expenses(id,owner_id,business_id,description,amount,currency,expense_date,status,source_type) VALUES
        (900,9,9,'Fuel',2.30,'USD','2026-01-03','pending',NULL),
        (901,9,9,'Cash',2.30,'USD','2026-01-03','approved','pos_register_entry')").execute(&pool).await?;
    let (a, b) = tokio::join!(s.import(9), s.import(9));
    assert_eq!(a? + b?, 2);
    let mut page = s.feeds(9, 0, 20, 0).await?;
    assert_eq!(
        s.bank(9, page.transactions[0].bank_account_id)
            .await?
            .balance,
        9.70
    );
    page.transactions[0].redact();
    assert_eq!(page.transactions[0].bank_account_id, 0);
    assert!(page.transactions[0].external_id.is_empty());
    let overview = s.overview(9).await?;
    assert_eq!(overview.suggestions.len(), 1);
    assert_eq!(overview.suggestions[0].score, 0.);
    assert!(matches!(
        s.reconcile(8, 7, 9, "expense", 900).await,
        Err(MatchError::Feed)
    ));
    assert!(matches!(
        s.reconcile(9, 7, 9, "expense", 901).await,
        Err(MatchError::Target)
    ));
    let (a, b) = tokio::join!(
        s.reconcile(9, 7, 9, "expense", 900),
        s.reconcile(9, 7, 10, "expense", 900)
    );
    assert!(matches!(
        (a, b),
        (Ok(_), Err(MatchError::Conflict)) | (Err(MatchError::Conflict), Ok(_))
    ));
    assert_eq!(s.overview(9).await?.unmatched_bank_txns.len(), 1);
    Ok(())
}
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
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn drafts_keep_every_line_in_order() -> sqlx::Result<()> {
    use crate::domain::Posting;
    let s = Store(sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?);
    sqlx::query("INSERT INTO finance_accounts(id,owner_id,business_id,name,type) VALUES(9001,90,90,'Cash','asset'),(9002,90,90,'Sales','revenue'),(9003,91,91,'Other','asset')").execute(&s.0).await?;
    let line = |account, debit, credit| Posting {
        account,
        debit,
        credit,
    };
    let lines = [line(9002, 0, 1050), line(9001, 1000, 0), line(9001, 50, 0)];
    let id = s.draft(90, 90, "2026-01-02", "Sale", &lines).await?;
    let entry = s.entries(90, Some(id), 1, 0).await?.remove(0);
    assert_eq!(
        entry
            .lines
            .iter()
            .map(|l| (l.account_id, l.debit, l.credit))
            .collect::<Vec<_>>(),
        [(9002, 0., 10.5), (9001, 10., 0.), (9001, 0.5, 0.)]
    );
    assert!(s
        .draft(
            90,
            90,
            "2026-01-02",
            "Sale",
            &[line(9001, 1, 0), line(9003, 0, 1)]
        )
        .await
        .is_err());
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn invoice_payments_spent_from_customer_credit_lower_2300() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?;
    // The method store credit spending will add: the journal must book it to
    // Customer deposits and credit, never to Bank.
    sqlx::raw_sql("ALTER TABLE finance_payments MODIFY COLUMN `method` enum('cash','bank_transfer','card','cheque','online','other','whish','omt','store_credit') CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL;
        INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,issue_date,due_date) VALUES(3101,31,31,'T3101','Example','2026-01-01','2026-01-02');
        INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method) VALUES(31,31,3101,4.50,'USD','2026-01-01','store_credit')").execute(&pool).await?;
    assert!(Store(pool.clone()).sync(31).await?);
    let lines: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT a.code,a.type,CAST(l.debit AS CHAR),CAST(l.credit AS CHAR) FROM finance_journal_entries e
         JOIN finance_journal_lines l ON l.entry_id=e.id JOIN finance_accounts a ON a.id=l.account_id AND a.business_id=e.business_id
         WHERE e.business_id=31 AND e.source_type='invoice_payment' ORDER BY l.id",
    )
    .fetch_all(&pool)
    .await?;
    let line = |code: &str, kind: &str, debit: &str, credit: &str| {
        (code.into(), kind.into(), debit.into(), credit.into())
    };
    assert_eq!(
        lines,
        [
            line("2300", "liability", "4.500", "0.000"),
            line("4000", "revenue", "0.000", "4.500")
        ]
    );
    Ok(())
}
