use crate::infrastructure::Store;

#[tokio::test]
#[ignore = "requires migrated ONION_TEST_DATABASE_URL"]
async fn unpaid_leaves_out_draft_invoices() -> sqlx::Result<()> {
    let url = std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL");
    let db = sqlx::MySqlPool::connect(&url).await?;
    let clean = "DELETE FROM finance_invoices WHERE business_id IN (8871,8872)";
    sqlx::raw_sql(clean).execute(&db).await?;
    // Each amount is a different power of two, so a wrong total names the status it let in.
    sqlx::raw_sql("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,issue_date,due_date,status,total,amount_due) VALUES
        (8871,8871,'1','x',CURDATE(),DATE_ADD(CURDATE(),INTERVAL 5 DAY),'draft',1,1),
        (8871,8871,'2','x',CURDATE(),DATE_ADD(CURDATE(),INTERVAL 5 DAY),'sent',2,2),
        (8871,8871,'3','x',CURDATE(),DATE_ADD(CURDATE(),INTERVAL 5 DAY),'viewed',4,4),
        (8871,8871,'4','x',CURDATE(),DATE_SUB(CURDATE(),INTERVAL 40 DAY),'partial',10,8),
        (8871,8871,'5','x',CURDATE(),DATE_SUB(CURDATE(),INTERVAL 40 DAY),'overdue',16,16),
        (8871,8871,'6','x',CURDATE(),DATE_SUB(CURDATE(),INTERVAL 40 DAY),'draft',32,32),
        (8871,8871,'7','x',CURDATE(),CURDATE(),'void',64,64),(8871,8871,'8','x',CURDATE(),CURDATE(),'cancelled',128,128),
        (8872,8872,'1','x',CURDATE(),CURDATE(),'sent',256,256)")
        .execute(&db).await?;
    let s = Store(db.clone());
    let aging = s.aging(8871).await?.aging.unwrap();
    assert_eq!(aging.total_outstanding, 30.);
    let bucket = |label: &str| {
        let found = aging.buckets.iter().find(|b| b.bucket == label).unwrap();
        (found.count, found.amount)
    };
    assert_eq!((bucket("current"), bucket("31-60")), ((2, 6.), (2, 24.)));
    let other = s.aging(8872).await?.aging.unwrap();
    assert_eq!(other.total_outstanding, 256.);
    sqlx::raw_sql(clean).execute(&db).await?;
    Ok(())
}
