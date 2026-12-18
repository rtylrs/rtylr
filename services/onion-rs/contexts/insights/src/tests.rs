use crate::{domain::period, infrastructure::Store};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn financial_series_and_aging() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/reports").await?;
    sqlx::raw_sql("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,paid_date,status,total,amount_due) VALUES
        (5,5,'P','Paid','2024-02-01','2024-02-28','2024-02-29','paid',15,0),
        (5,5,'A','Due',CURDATE(),CURDATE(),NULL,'sent',12,12),
        (5,5,'B','Late',CURDATE(),DATE_SUB(CURDATE(),INTERVAL 31 DAY),NULL,'partial',15,4),
        (5,5,'C','Void',CURDATE(),CURDATE(),NULL,'void',15,15);
        INSERT INTO finance_expenses(owner_id,business_id,description,amount,expense_date,status) VALUES
        (5,5,'Fuel',1.125,'2024-02-02','approved'),(5,5,'Hotel',4,'2024-02-02','pending')").execute(&pool).await?;
    let s = Store(pool);
    let today = chrono::NaiveDate::from_ymd_opt(2024, 2, 20).unwrap();
    assert!(period("month", today, false).is_none());
    assert!(period("2024-02-29,2024-02-01", today, false).is_none());
    let flow = s
        .flow(5, period("this_month", today, true).unwrap())
        .await?
        .analytics
        .unwrap();
    assert_eq!(flow.trend.len(), 29);
    assert_eq!(flow.trend[28].inflow, 15.);
    assert_eq!(flow.outflows, 1.13);
    let expenses = s
        .expenses(5, period("2024-02-01,2024-02-29", today, false).unwrap())
        .await?
        .analytics
        .unwrap();
    assert_eq!(expenses.by_category[0].percentage, 100.);
    assert_eq!(expenses.total, flow.outflows);
    let aging = s.aging(5).await?.aging.unwrap();
    assert_eq!(aging.total_outstanding, 16.);
    assert_eq!(aging.buckets.len(), 5);
    assert_eq!(aging.buckets[1].count, 0);
    assert_eq!(aging.buckets[2].amount, 4.);
    Ok(())
}
