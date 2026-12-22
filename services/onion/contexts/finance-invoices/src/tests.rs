use crate::{domain::Page, infrastructure::Store, wire::ListInvoicesRequest};
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn payment_replay_and_balance_guard() -> sqlx::Result<()> {
    use crate::{domain::PaymentError, payments::RecordPaymentRequest};
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/invoices").await?;
    sqlx::query("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,issue_date,due_date,total,amount_due) VALUES(400,4,4,'D','Customer','2026-01-01','2026-01-10',10,10)").execute(&pool).await?;
    let s = Store(pool);
    let payment = |amount, reference: &str| RecordPaymentRequest {
        invoice_id: 400,
        amount,
        currency: "USD".into(),
        method: "card".into(),
        payment_date: "2026-01-02".into(),
        reference: reference.into(),
        notes: String::new(),
    };
    let (a, b) = tokio::join!(
        s.pay(4, payment(6.15, "first")),
        s.pay(4, payment(6.15, "first"))
    );
    assert_eq!(a.unwrap().id, b.unwrap().id);
    assert!(matches!(
        s.pay(4, payment(3.86, "excess")).await,
        Err(PaymentError::Excess)
    ));
    let last = s.pay(4, payment(3.85, "last")).await.unwrap();
    assert_eq!(last.id, s.pay(4, payment(3.85, "last")).await.unwrap().id);
    assert!(s.notice(4, 400).await?.3);
    let result = s.detail(4, 400).await?;
    assert_eq!(result.payments.len(), 2);
    assert_eq!(result.invoice.unwrap().status, "paid");
    Ok(())
}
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
    use crate::wire::{CreateInvoiceRequest, InvoiceItem};
    let mut input = CreateInvoiceRequest {
        client_name: "Example".into(),
        client_email: "example@example.invalid".into(),
        currency: "USD".into(),
        issue_date: "2026-01-01".into(),
        due_date: "2026-01-02".into(),
        discount_type: "fixed".into(),
        discount_value: 0.01,
        tax_rate: 10.,
        items: vec![
            InvoiceItem {
                description: "Item".into(),
                quantity: 1.,
                unit_price: 1.,
                tax_rate: 10.,
                ..Default::default()
            };
            3
        ],
        ..Default::default()
    };
    let draft = s.save(5, 8, None, input.clone()).await.unwrap();
    let inv = s.detail(5, draft).await?.invoice.unwrap();
    assert_eq!((inv.subtotal, inv.tax_amount, inv.total), (3., 0.60, 3.59));
    assert_eq!(inv.items[0].total, 1.09);
    input.items.truncate(1);
    s.save(5, 8, Some(draft), input.clone()).await.unwrap();
    assert_eq!(s.detail(5, draft).await?.invoice.unwrap().items.len(), 1);
    let invoice = s.detail(5, draft).await?.invoice.unwrap();
    s.send(5, &invoice).await?;
    let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 3).unwrap();
    let candidate = s
        .candidates(day)
        .await?
        .into_iter()
        .find(|v| v.id == draft)
        .unwrap();
    assert_eq!(candidate.stage(day), Some(1));
    assert_eq!(candidate.stage(day + chrono::Days::new(3)), None);
    assert_eq!(candidate.stage(day + chrono::Days::new(6)), Some(2));
    assert_eq!(candidate.stage(day + chrono::Days::new(31)), Some(3));
    let (a, b) = tokio::join!(s.claim(5, draft, 1), s.claim(5, draft, 1));
    assert_ne!(a?, b?);
    assert!(!s.claim(4, draft, 2).await?);
    assert_eq!(sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM email_jobs WHERE priority=5 AND to_email='example@example.invalid' AND subject=?").bind(format!("Invoice {} from rtylr",invoice.invoice_number)).fetch_one(&s.0).await?,1);
    assert!(matches!(
        s.save(5, 8, Some(draft), input).await,
        Err(crate::domain::draft::Error::Locked)
    ));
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
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn saving_a_draft_replaces_its_lines_in_order() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/invoices").await?;
    let s = Store(pool);
    let form = |names: &[&str]| crate::wire::CreateInvoiceRequest {
        client_name: "Example".into(),
        issue_date: "2026-01-02".into(),
        due_date: "2026-01-10".into(),
        currency: "USD".into(),
        discount_type: "fixed".into(),
        items: names
            .iter()
            .enumerate()
            .map(|(i, name)| crate::wire::InvoiceItem {
                description: (*name).into(),
                quantity: 2.,
                unit: "hour".into(),
                unit_price: 1.25,
                sort_order: i as _,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let id = s.save(8, 8, None, form(&["b", "a", "c"])).await.unwrap();
    let names = |r: crate::wire::GetInvoiceResponse| {
        r.invoice
            .unwrap()
            .items
            .into_iter()
            .map(|i| (i.description, i.unit, i.total))
            .collect::<Vec<_>>()
    };
    let row = |name: &str| (name.to_string(), "hour".to_string(), 2.5);
    assert_eq!(names(s.detail(8, id).await?), ["b", "a", "c"].map(row));
    s.save(8, 8, Some(id), form(&["z", "b"])).await.unwrap();
    assert_eq!(names(s.detail(8, id).await?), ["z", "b"].map(row));
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn every_overdue_invoice_gets_its_notice() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/invoices").await?;
    let today = chrono::NaiveDate::from_ymd_opt(2031, 6, 1).unwrap();
    sqlx::query("DELETE FROM finance_invoices WHERE business_id IN (90,91)")
        .execute(&pool)
        .await?;
    let mut rows = sqlx::QueryBuilder::<sqlx::MySql>::new("INSERT INTO finance_invoices(owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,total,amount_due,overdue_notice_stage) ");
    // A business with many invoices that already had this week's notice, then one invoice
    // for each day another business could be late.
    let sent = (0..1_100).map(|n| (90, n, 2, 1));
    let due = (0..=34).map(|days| (91, days, days, 0));
    rows.push_values(sent.chain(due), |mut row, (business, n, days, stage)| {
        row.push_bind(business)
            .push_bind(business)
            .push_bind(format!("O-{n}"))
            .push("'Customer','sent','2031-01-01'")
            .push_bind(today - chrono::Duration::days(days))
            .push("10,10")
            .push_bind(stage);
    });
    rows.build().execute(&pool).await?;
    let found: Vec<_> = Store(pool.clone())
        .candidates(today)
        .await?
        .into_iter()
        .filter(|candidate| matches!(candidate.business, 90 | 91))
        .map(|c| (c.business, (today - c.due).num_days(), c.stage(today)))
        .collect();
    let mut expected = Vec::new();
    for (days, stage) in [(1..=3, 1), (7..=9, 2), (30..=32, 3)] {
        expected.extend(days.map(|day| (91, day, Some(stage))));
    }
    assert_eq!(found, expected);
    sqlx::query("DELETE FROM finance_invoices WHERE business_id IN (90,91)")
        .execute(&pool)
        .await?;
    Ok(())
}
