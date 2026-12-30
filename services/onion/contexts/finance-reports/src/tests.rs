use crate::{domain::Range, infrastructure::Store, tax::UpdateTaxConfigRequest};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn reports_use_paid_dates_and_skip_unvalued_till_amounts() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?;
    let s = Store(pool.clone());
    sqlx::raw_sql("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,paid_date,status,total,tax_amount) VALUES(2,1,'T8','Example','2023-12-31','2024-02-29','2024-02-29','paid',100,10);
    INSERT INTO finance_expenses(owner_id,business_id,description,amount,currency,expense_date,status,source_type,original_currency,is_tax_deductible,tax_amount) VALUES
    (2,1,'Fuel',1.125,'KWD','2024-02-01','approved',NULL,NULL,TRUE,0.1),
    (2,1,'Foreign',120,'EUR','2024-02-12','pending','pos_register_entry','EUR',FALSE,0),
    (2,1,'Pending',20,'USD','2024-02-29','pending',NULL,NULL,FALSE,0),
    (2,1,'Outside',8,'USD','2024-03-01','approved',NULL,NULL,FALSE,1),
    (2,2,'Other',10,'USD','2024-02-12','approved',NULL,NULL,TRUE,2)").execute(&pool).await?;
    let feb = || Range::new("month".into(), "2024-02-14");
    let dashboard = s.dashboard(1, feb().start).await?;
    assert_eq!(dashboard.total_revenue_mtd, 0.);
    assert_eq!(dashboard.monthly[5].revenue, 100.);
    assert_eq!(dashboard.pending_expenses, 20.);
    assert_eq!(dashboard.recent_activity[0].description, "Outside");
    sqlx::raw_sql("CREATE TABLE businesses(id BIGINT PRIMARY KEY,currency VARCHAR(3),is_active BOOLEAN);
        INSERT INTO businesses VALUES(1,'KWD',TRUE);
        INSERT INTO finance_accounts(id,owner_id,business_id,name,type,currency,balance) VALUES(1,1,1,'Till','asset','KWD',10),(2,1,1,'Sales','revenue','KWD',0),(3,1,1,'Foreign','asset','USD',30);
        INSERT INTO finance_journal_entries(id,owner_id,business_id,date,status) VALUES(1,1,1,'2024-02-29','posted');
        INSERT INTO finance_journal_lines(entry_id,account_id,debit,credit) VALUES(1,1,3.125,0),(1,2,0,3.125)").execute(&pool).await?;
    let before = s.sheet(1, feb().start).await?;
    let after = s.sheet(1, feb().end).await?;
    assert_eq!(
        (before.total_assets, after.total_assets, after.net_income),
        (10., 13.125, 3.125)
    );
    assert_eq!(after.lines.len(), 1);
    let daily = s.daily(1, feb()).await?;
    assert_eq!(daily.days.len(), 29);
    assert_eq!(daily.days[28].inflow, 100.);
    assert_eq!(daily.days[0].outflow, 1.13);
    let flow = s.flow(1, feb()).await?;
    assert_eq!((flow.operating_inflow, flow.operating_outflow), (0., 1.125));
    let pl = s.pl(1, feb()).await?;
    assert_eq!(pl.net_profit, 98.875);
    assert_eq!((pl.pending_expenses, pl.pending_expense_count), (20., 2));
    assert_eq!(pl.expenses_by_category[0].category_id, None);
    let tax = s.tax_report(1, feb()).await?;
    assert_eq!((tax.tax_collected, tax.tax_owed), (10., 0.1));
    assert_eq!(
        s.pl(1, Range::new("quarter".into(), "2024-01-01"))
            .await?
            .net_profit,
        90.875
    );
    for name in ["First", "Second"] {
        s.replace(
            1,
            2,
            UpdateTaxConfigRequest {
                tax_name: name.into(),
                tax_rate: 5.125,
                is_active: true,
                is_inclusive: true,
            },
        )
        .await?;
    }
    let current = s.default_tax(1).await?;
    assert_eq!(current.tax_name, "Second");
    assert_eq!(current.tax_rate, 5.13);
    assert!(matches!(
        s.default_tax(2).await,
        Err(sqlx::Error::RowNotFound)
    ));
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn lifetime_totals_read_two_and_three_decimals() -> sqlx::Result<()> {
    let url = "mysql://root:fixture@127.0.0.1:33306/reports";
    let source = sqlx::MySqlPool::connect(url).await?;
    sqlx::raw_sql(
        "DROP DATABASE IF EXISTS threedecimalreports; CREATE DATABASE threedecimalreports;
        CREATE TABLE threedecimalreports.finance_invoices LIKE finance_invoices;
        CREATE TABLE threedecimalreports.finance_expenses LIKE finance_expenses;
        INSERT INTO threedecimalreports.finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,status,total,project_id) VALUES
        (1,1,'1','A','2026-01-01','2026-01-01','paid',100,7),(1,1,'2','A','2026-01-01','2026-01-01','paid',0.10,7),(1,2,'1','B','2026-01-01','2026-01-01','paid',9,7);
        INSERT INTO threedecimalreports.finance_expenses(owner_id,business_id,description,amount,expense_date,status) VALUES(1,1,'Fuel',40.5,'2026-01-01','approved')",
    )
    .execute(&source)
    .await?;
    let options: sqlx::mysql::MySqlConnectOptions = url.parse()?;
    let pool = sqlx::MySqlPool::connect_with(options.database("threedecimalreports")).await?;
    let store = Store(pool.clone());
    let today = chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
    for scale in [2, 3] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "ALTER TABLE finance_invoices MODIFY total decimal(19,{scale}), MODIFY amount_paid decimal(19,{scale}), MODIFY amount_due decimal(19,{scale})"
        )))
        .execute(&pool)
        .await?;
        let report = store.lifetime(1).await?;
        assert_eq!(
            (
                report.total_revenue,
                report.total_expenses,
                report.net_profit
            ),
            (100.1, 40.5, 59.6),
            "scale {scale}"
        );
        assert_eq!(store.project_invoices(1, 7, today).await?.1, 10_010);
    }
    sqlx::query("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,status,total) VALUES(1,1,'3','A','2026-01-01','2026-01-01','paid',1.235)")
        .execute(&pool).await?;
    assert_eq!(store.lifetime(1).await?.total_revenue, 101.335);
    sqlx::raw_sql("DROP DATABASE threedecimalreports")
        .execute(&pool)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_dashboard_lists_what_open_invoices_still_owe_after_their_due_date() -> sqlx::Result<()>
{
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (b, other) = (9_605_001_i64, 9_605_002_i64);
    let clean = format!("DELETE FROM finance_invoices WHERE business_id IN ({b},{other})");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES
        ({b},{b},'cancelled','A','cancelled','2026-01-01','2026-01-02',50,0,50,'USD'),
        ({b},{b},'void','A','void','2026-01-01','2026-01-03',50,0,50,'USD'),
        ({b},{b},'draft','A','draft','2026-01-01','2026-01-04',50,0,50,'USD'),
        ({b},{b},'settled','A','overdue','2026-01-01','2026-01-05',50,50,0,'USD'),
        ({b},{b},'sent','A','sent','2026-01-01','2026-01-06',10,0,10,'USD'),
        ({b},{b},'viewed','A','viewed','2026-01-01','2026-01-07',20,0,20,'USD'),
        ({b},{b},'partial','A','partial','2026-01-01','2026-01-08',30,5,25,'USD'),
        ({b},{b},'overdue','A','overdue','2026-01-01','2026-01-09',40,0,40,'USD'),
        ({b},{b},'one cent','A','partial','2026-01-01','2026-01-10',10,9.99,0.01,'USD'),
        ({b},{b},'sixth','A','sent','2026-01-01','2026-01-11',5,0,5,'USD'),
        ({b},{b},'due today','A','sent','2026-01-01','2026-01-20',60,0,60,'USD'),
        ({other},{other},'other','B','sent','2026-01-01','2026-01-06',70,0,70,'USD')")))
        .execute(&pool).await?;
    let today = chrono::NaiveDate::from_ymd_opt(2026, 1, 20).unwrap();
    let dashboard = Store(pool.clone()).dashboard(b, today).await?;
    let listed: Vec<_> = dashboard
        .overdue_invoices
        .iter()
        .map(|i| (i.invoice_number.as_str(), i.amount_due, i.days_overdue))
        .collect();
    assert_eq!(
        listed,
        [
            ("sent", 10., 14),
            ("viewed", 20., 13),
            ("partial", 25., 12),
            ("overdue", 40., 11),
            ("one cent", 0.01, 10)
        ]
    );
    assert_eq!(dashboard.overdue_invoice_count, 6);
    assert_eq!(dashboard.overdue_amount, 100.01);
    assert_eq!(dashboard.total_receivable, 160.01);
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}
