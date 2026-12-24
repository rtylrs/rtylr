use crate::{domain::normalize, infrastructure::Store, wire::UpdateRecurringInvoiceBody};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn concurrent_month_end_generation_copies_items_once() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/recurring").await?;
    let s = Store(pool.clone());
    sqlx::raw_sql("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,customer_id,client_name,issue_date,due_date,total) VALUES(1,3,2,'T1',7,'Example','2023-10-01','2023-10-11',12);
        INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit_price,total) VALUES(1,'Service',2,6,12)").execute(&pool).await?;
    let today = chrono::NaiveDate::from_ymd_opt(2024, 1, 31).unwrap();
    let mut input = UpdateRecurringInvoiceBody {
        template_invoice_id: Some(1),
        frequency: "monthly".into(),
        next_invoice_date: today.to_string(),
        end_date: Some("2024-02-28".into()),
        is_active: None,
    };
    let id = s.save(2, None, input.clone()).await?;
    s.save(3, None, input.clone()).await?;
    s.active(2, id, false).await?;
    assert!(s.due(today).await?.is_empty());
    input.template_invoice_id = None;
    input.end_date = None;
    s.save(2, Some(id), input.clone()).await?;
    assert!(!s.read(2, Some(id), 1, 0).await?[0].is_active);
    s.active(2, id, true).await?;
    assert_eq!(s.due(today).await?, vec![(id, 2)]);
    let (a, b) = tokio::join!(s.generate(2, id, today), s.generate(2, id, today));
    assert!(matches!(
        (a, b),
        (Ok(()), Err(sqlx::Error::RowNotFound)) | (Err(sqlx::Error::RowNotFound), Ok(()))
    ));
    let row = s.read(2, Some(id), 1, 0).await?.remove(0);
    assert_eq!(row.next_invoice_date, "2024-02-29");
    assert!(!row.is_active);
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM finance_invoices i JOIN finance_invoice_items l ON i.id=l.invoice_id WHERE i.invoice_number LIKE 'REC-%' AND i.customer_id=7 AND i.status='draft' AND i.due_date='2024-02-10' AND i.amount_due=12 AND l.quantity=2").fetch_one(&pool).await?,1);
    input.end_date = Some("2024-02-30".into());
    assert!(normalize(input.clone()).is_err());
    input.end_date = Some(" ".into());
    s.save(2, Some(id), normalize(input).unwrap()).await?;
    assert!(s.read(2, Some(id), 1, 0).await?[0].end_date.is_none());
    Ok(())
}
