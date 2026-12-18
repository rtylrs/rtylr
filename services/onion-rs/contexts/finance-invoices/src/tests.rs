use crate::{domain::Page, infrastructure::Store, wire::ListInvoicesRequest};
#[tokio::test]
#[ignore = "isolated Finance and HR schemas"]
async fn filtered_invoice_history_and_unbilled_time() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/invoices").await?;
    sqlx::raw_sql("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,customer_id,project_id,issue_date,due_date) VALUES
        (1,1,1,'A','Northwind',8,7,'2026-01-01','2026-01-10'),
        (2,1,1,'B','Northwind',9,6,'2026-01-01','2026-01-10'),
        (3,2,2,'C','Northwind',8,6,'2026-01-01','2026-01-10');
        INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit_price,total) VALUES(1,'Service',1.125,8,9);
        INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,payment_date,method) VALUES
        (1,1,1,5,'2026-01-03','cash'),(1,1,1,4,'2026-01-02','card');
        INSERT INTO hr_time_entries(owner_id,business_id,employee_id,date,duration_minutes,is_billable,status,billable_invoice_id) VALUES
        (1,1,7,'2026-01-01',15,1,'approved',NULL),(1,1,7,'2026-01-02',30,1,'approved',NULL),
        (1,1,7,'2026-01-01',60,1,'approved',1),(1,1,7,'2026-01-01',60,1,'draft',NULL),
        (2,2,7,'2026-01-01',60,1,'approved',NULL)").execute(&pool).await?;
    sqlx::raw_sql(
        "CREATE TABLE flow_projects(id BIGINT PRIMARY KEY,business_id BIGINT);
        INSERT INTO flow_projects VALUES(7,1),(8,2)",
    )
    .execute(&pool)
    .await?;
    let s = Store(pool);
    use crate::domain::ProjectError;
    assert!(matches!(
        s.project(1, 2, 8).await,
        Err(ProjectError::Missing)
    ));
    s.project(1, 2, 7).await.unwrap();
    assert_eq!(s.detail(1, 2).await?.invoice.unwrap().project_id, Some(7));
    s.project(1, 2, 0).await.unwrap();
    assert!(!s.status(1, 2, "paid").await?);
    assert!(s.status(1, 2, "sent").await?);
    s.delete_draft(1, 2).await?;
    assert!(s.status(1, 2, "void").await?);
    assert!(matches!(
        s.project(1, 2, 7).await,
        Err(ProjectError::Locked)
    ));
    assert!(!s.status(1, 2, "draft").await?);
    s.delete_draft(2, 3).await?;
    assert!(matches!(
        s.detail(2, 3).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let page = s
        .list(
            1,
            ListInvoicesRequest {
                customer_id: Some(8),
                project_id: Some(6),
                search: "North".into(),
                ..Default::default()
            },
        )
        .await?;
    assert_eq!(page.invoices.len(), 1);
    assert_eq!(page.invoices[0].id, 1);
    assert!(matches!(
        s.detail(2, 1).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let detail = s.detail(1, 1).await?;
    assert_eq!(detail.invoice.unwrap().items[0].quantity, 1.125);
    assert_eq!(detail.payments[0].amount, 4.);
    let time = s.billable(1, Page::new(1, 1)).await?;
    assert_eq!(
        (time.total, time.total_minutes, time.has_more),
        (2, 45, true)
    );
    assert_eq!(time.entries[0].duration_minutes, 15);
    Ok(())
}
