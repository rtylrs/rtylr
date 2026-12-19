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
