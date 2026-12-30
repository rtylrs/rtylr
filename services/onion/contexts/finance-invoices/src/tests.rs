use crate::{domain::Page, infrastructure::Store, wire::ListInvoicesRequest};
fn fixture_url() -> String {
    std::env::var("ONION_TEST_INVOICES_DATABASE_URL")
        .unwrap_or_else(|_| "mysql://root:fixture@127.0.0.1:33306/invoices".into())
}
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn payment_replay_and_balance_guard() -> sqlx::Result<()> {
    use crate::{domain::PaymentError, payments::RecordPaymentRequest};
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
    // Far above the ids the other tests get on insert while they run alongside it.
    sqlx::query("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,issue_date,due_date,total,amount_due) VALUES(900400,4,4,'D','Customer','2026-01-01','2026-01-10',10,10)").execute(&pool).await?;
    let s = Store(pool);
    let payment = |amount, reference: &str| RecordPaymentRequest {
        invoice_id: 900400,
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
    assert!(s.notice(4, 900400).await?.3);
    let result = s.detail(4, 900400).await?;
    assert_eq!(result.payments.len(), 2);
    assert_eq!(result.invoice.unwrap().status, "paid");
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_lira_invoice_is_saved_and_paid_in_full() -> sqlx::Result<()> {
    use crate::{
        payments::RecordPaymentRequest,
        wire::{CreateInvoiceRequest, InvoiceItem},
    };
    let s = Store(sqlx::MySqlPool::connect(&fixture_url()).await?);
    // 150,000,000.00 overflowed decimal(10,2).
    let input = CreateInvoiceRequest {
        client_name: "Lira".into(),
        currency: "LBP".into(),
        issue_date: "2026-01-01".into(),
        due_date: "2026-01-02".into(),
        discount_type: "fixed".into(),
        items: vec![InvoiceItem {
            description: "Item".into(),
            quantity: 1.,
            unit_price: 150_000_000.,
            tax_rate: 11.,
            ..Default::default()
        }],
        ..Default::default()
    };
    let id = s.save(41, 41, None, input).await.unwrap();
    let invoice = s.detail(41, id).await?.invoice.unwrap();
    assert_eq!(
        (invoice.subtotal, invoice.tax_amount, invoice.total),
        (150_000_000., 16_500_000., 166_500_000.)
    );
    let pay = RecordPaymentRequest {
        invoice_id: id,
        amount: 166_500_000.,
        currency: "LBP".into(),
        method: "cash".into(),
        payment_date: "2026-01-02".into(),
        reference: "lira".into(),
        notes: String::new(),
    };
    assert_eq!(s.pay(41, pay).await.unwrap().amount, 166_500_000.);
    let paid = s.detail(41, id).await?.invoice.unwrap();
    assert_eq!((paid.status.as_str(), paid.amount_due), ("paid", 0.));
    Ok(())
}
#[tokio::test]
#[ignore = "isolated Finance and HR schemas"]
async fn filtered_invoice_history_and_unbilled_time() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
    // High ids: other tests share this table and take the low, automatic ones.
    sqlx::raw_sql("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,customer_id,project_id,issue_date,due_date) VALUES
        (800001,1,1,'A','Northwind',8,7,'2026-01-01','2026-01-10'),
        (800002,1,1,'B','Northwind',9,6,'2026-01-01','2026-01-10'),
        (800003,2,2,'C','Northwind',8,6,'2026-01-01','2026-01-10');
        INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit_price,total) VALUES(800001,'Service',1.125,8,9);
        INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,payment_date,method) VALUES
        (1,1,800001,5,'2026-01-03','cash'),(1,1,800001,4,'2026-01-02','card');
        INSERT INTO hr_time_entries(owner_id,business_id,employee_id,date,duration_minutes,is_billable,status,billable_invoice_id) VALUES
        (1,1,7,'2026-01-01',15,1,'approved',NULL),(1,1,7,'2026-01-02',30,1,'approved',NULL),
        (1,1,7,'2026-01-01',60,1,'approved',800001),(1,1,7,'2026-01-01',60,1,'draft',NULL),
        (2,2,7,'2026-01-01',60,1,'approved',NULL)").execute(&pool).await?;
    sqlx::raw_sql(
        "CREATE TABLE flow_projects(id BIGINT PRIMARY KEY,business_id BIGINT);
        INSERT INTO flow_projects VALUES(7,1),(8,2)",
    )
    .execute(&pool)
    .await?;
    let s = Store(pool);
    use crate::domain::{ProjectError, StatusError};
    use crate::wire::{CreateInvoiceRequest, InvoiceItem};
    let mut input = CreateInvoiceRequest {
        client_name: "Example".into(),
        client_email: "example@example.invalid".into(),
        currency: "USD".into(),
        issue_date: "2026-01-01".into(),
        due_date: "2026-01-02".into(),
        discount_type: "fixed".into(),
        discount_value: 0.01,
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
    assert_eq!((inv.subtotal, inv.tax_amount, inv.total), (3., 0.30, 3.29));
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
        s.project(1, 800002, 8).await,
        Err(ProjectError::Missing)
    ));
    s.project(1, 800002, 7).await.unwrap();
    assert_eq!(
        s.detail(1, 800002).await?.invoice.unwrap().project_id,
        Some(7)
    );
    s.project(1, 800002, 0).await.unwrap();
    assert!(matches!(
        s.status(1, 800002, "paid").await,
        Err(StatusError::Closed)
    ));
    s.status(1, 800002, "sent").await.unwrap();
    s.delete_draft(1, 800002).await?;
    s.status(1, 800002, "void").await.unwrap();
    assert!(matches!(
        s.project(1, 800002, 7).await,
        Err(ProjectError::Locked)
    ));
    assert!(matches!(
        s.status(1, 800002, "draft").await,
        Err(StatusError::Closed)
    ));
    s.delete_draft(2, 800003).await?;
    assert!(matches!(
        s.detail(2, 800003).await,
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
    assert_eq!(page.invoices[0].id, 800001);
    assert!(matches!(
        s.detail(2, 800001).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let detail = s.detail(1, 800001).await?;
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
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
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
async fn a_saved_line_keeps_a_quantity_with_three_decimals() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
    let s = Store(pool);
    let form = crate::wire::CreateInvoiceRequest {
        client_name: "Example".into(),
        issue_date: "2026-01-02".into(),
        due_date: "2026-01-10".into(),
        currency: "USD".into(),
        discount_type: "fixed".into(),
        items: vec![crate::wire::InvoiceItem {
            description: "Coffee, kg".into(),
            quantity: 2.125,
            unit_price: 8.,
            ..Default::default()
        }],
        ..Default::default()
    };
    let id = s.save(9, 9, None, form).await.unwrap();
    let invoice = s.detail(9, id).await?.invoice.unwrap();
    // Read back as priced: 2.125 x 8 = 17.00, not 2.12 x 8 = 16.96.
    assert_eq!(invoice.items[0].quantity, 2.125);
    assert_eq!((invoice.items[0].total, invoice.total), (17., 17.));
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn every_overdue_invoice_gets_its_notice() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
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

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn saved_invoice_keeps_the_previewed_totals_in_each_business() -> sqlx::Result<()> {
    use crate::{
        domain::draft::Error,
        wire::{CreateInvoiceRequest, InvoiceItem},
    };
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (cafe, bakery) = (7101_i64, 7102_i64);
    for sql in [
        "DELETE i FROM finance_invoice_items i JOIN finance_invoices v ON v.id=i.invoice_id WHERE v.business_id IN (?,?)",
        "DELETE FROM finance_invoices WHERE business_id IN (?,?)",
        "DELETE FROM finance_invoice_sequences WHERE business_id IN (?,?)",
        "DELETE FROM finance_outbox WHERE business_id IN (?,?)",
    ] {
        sqlx::query(sql).bind(cafe).bind(bakery).execute(&pool).await?;
    }
    let s = Store(pool);
    let form = |currency: &str, tax: f64, discount: (&str, f64), lines: &[(f64, f64, f64)]| {
        CreateInvoiceRequest {
            client_name: "[test] Customer".into(),
            client_email: "customer@example.invalid".into(),
            issue_date: "2026-12-23".into(),
            due_date: "2027-01-22".into(),
            currency: currency.into(),
            discount_type: discount.0.into(),
            discount_value: discount.1,
            tax_rate: tax,
            items: lines
                .iter()
                .map(|&(quantity, unit_price, tax_rate)| InvoiceItem {
                    description: "Line".into(),
                    quantity,
                    unit: "item".into(),
                    unit_price,
                    tax_rate,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    };
    let saved = |b: i64, id: i64| {
        let s = &s;
        async move {
            let v = s.detail(b, id).await?.invoice.unwrap();
            let lines: Vec<f64> = v.items.iter().map(|i| i.total).collect();
            Ok::<_, sqlx::Error>((
                v.invoice_number,
                v.currency,
                (v.subtotal, v.discount_amount, v.tax_rate, v.tax_amount),
                (v.total, v.amount_due),
                lines,
            ))
        }
    };
    let usd = |n: &str, totals, due, lines: &[f64]| {
        (
            n.to_string(),
            "USD".to_string(),
            totals,
            due,
            lines.to_vec(),
        )
    };

    // What the Portal sends: the rate on each line and none on the invoice.
    let lines = [(3., 19.99, 11.), (1., 250., 11.), (2., 12.5, 0.)];
    let id = s
        .save(cafe, 1, None, form("USD", 0., ("fixed", 15.), &lines))
        .await
        .unwrap();
    assert_eq!(
        saved(cafe, id).await?,
        usd(
            "INV-2026-0001",
            (334.97, 15., 0., 32.57),
            (352.54, 352.54),
            &[63.58, 265.08, 23.88]
        )
    );
    let percent = s
        .save(
            cafe,
            1,
            None,
            form("USD", 0., ("percentage", 10.), &[(1., 100., 8.5)]),
        )
        .await
        .unwrap();
    assert_eq!(
        saved(cafe, percent).await?,
        usd(
            "INV-2026-0002",
            (100., 10., 0., 7.65),
            (97.65, 97.65),
            &[97.65]
        )
    );

    // Both rates would tax each line twice: refused, nothing stored and no number used.
    for update in [None, Some(id)] {
        let both = form("USD", 8.5, ("fixed", 0.), &[(1., 100., 8.5)]);
        match s.save(cafe, 1, update, both).await {
            Err(Error::Invalid(m)) => assert!(m.contains("not both"), "{m}"),
            other => panic!("expected a refusal, got {:?}", other.map(|_| ())),
        }
    }
    assert_eq!(saved(cafe, id).await?.3, (352.54, 352.54));

    let zero = s
        .save(
            cafe,
            1,
            None,
            form("USD", 0., ("fixed", 0.), &[(2., 49.99, 0.)]),
        )
        .await
        .unwrap();
    assert_eq!(
        saved(cafe, zero).await?,
        usd(
            "INV-2026-0003",
            (99.98, 0., 0., 0.),
            (99.98, 99.98),
            &[99.98]
        )
    );
    let header = s
        .save(
            cafe,
            1,
            None,
            form("USD", 11., ("fixed", 0.), &[(1., 100., 0.)]),
        )
        .await
        .unwrap();
    assert_eq!(
        saved(cafe, header).await?,
        usd("INV-2026-0004", (100., 0., 11., 11.), (111., 111.), &[100.])
    );

    // A second business numbers its own invoices and cannot read the first one's.
    let lbp = s
        .save(
            bakery,
            2,
            None,
            form("LBP", 0., ("fixed", 100_000.), &[(3., 1_250_000., 11.)]),
        )
        .await
        .unwrap();
    assert_eq!(
        saved(bakery, lbp).await?,
        (
            "INV-2026-0001".to_string(),
            "LBP".to_string(),
            (3_750_000., 100_000., 0., 401_500.),
            (4_051_500., 4_051_500.),
            vec![4_051_500.]
        )
    );
    let mixed = s
        .save(
            bakery,
            2,
            None,
            form(
                "LBP",
                0.,
                ("percentage", 5.),
                &[(2., 450_000., 11.), (1., 89_500., 0.)],
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        saved(bakery, mixed).await?.2,
        (989_500., 49_475., 0., 94_050.)
    );
    assert_eq!(saved(bakery, mixed).await?.3, (1_034_075., 1_034_075.));
    assert!(matches!(
        s.detail(bakery, id).await,
        Err(sqlx::Error::RowNotFound)
    ));
    let listed = s
        .list(cafe, ListInvoicesRequest::default())
        .await?
        .invoices
        .into_iter()
        .map(|v| (v.invoice_number, v.total))
        .collect::<Vec<_>>();
    assert_eq!(
        listed,
        [
            ("INV-2026-0004", 111.),
            ("INV-2026-0003", 99.98),
            ("INV-2026-0002", 97.65),
            ("INV-2026-0001", 352.54)
        ]
        .map(|(n, t)| (n.to_string(), t))
    );
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_portal_payment_reads_balances_kept_with_three_decimals() -> sqlx::Result<()> {
    use crate::{domain::PaymentError, payments::RecordPaymentRequest};
    let url = fixture_url();
    sqlx::raw_sql(
        "DROP DATABASE IF EXISTS threedecimalinvoices; CREATE DATABASE threedecimalinvoices;
        CREATE TABLE threedecimalinvoices.finance_invoices LIKE finance_invoices;
        CREATE TABLE threedecimalinvoices.finance_invoice_items LIKE finance_invoice_items;
        CREATE TABLE threedecimalinvoices.finance_payments LIKE finance_payments;
        ALTER TABLE threedecimalinvoices.finance_invoices MODIFY total decimal(19,3), MODIFY amount_paid decimal(19,3), MODIFY amount_due decimal(19,3);
        ALTER TABLE threedecimalinvoices.finance_payments MODIFY amount decimal(19,3) NOT NULL;
        INSERT INTO threedecimalinvoices.finance_invoices(id,owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,currency,total,amount_due) VALUES
        (1,1,1,'1','A','sent','2026-01-01','2026-01-10','KWD',100,100),(2,2,2,'1','B','sent','2026-01-01','2026-01-10','KWD',1.235,1.235)",
    )
    .execute(&sqlx::MySqlPool::connect(&url).await?)
    .await?;
    let options: sqlx::mysql::MySqlConnectOptions = url.parse()?;
    let pool = sqlx::MySqlPool::connect_with(options.database("threedecimalinvoices")).await?;
    let store = Store(pool.clone());
    let payment = |invoice_id, amount, reference: &str| RecordPaymentRequest {
        invoice_id,
        amount,
        currency: "KWD".into(),
        method: "card".into(),
        payment_date: "2026-01-02".into(),
        reference: reference.into(),
        notes: String::new(),
    };
    store.pay(1, payment(1, 40.25, "a")).await.unwrap();
    assert!(matches!(
        store.pay(1, payment(1, 59.76, "b")).await,
        Err(PaymentError::Excess)
    ));
    store.pay(1, payment(1, 59.75, "c")).await.unwrap();
    let paid = store.detail(1, 1).await?.invoice.unwrap();
    assert_eq!(
        (paid.status.as_str(), paid.amount_paid, paid.amount_due),
        ("paid", 100., 0.)
    );
    // Payments are counted in hundredths, so 1.24 would overpay this balance
    // by five fils and still be recorded as exact.
    assert!(matches!(
        store.pay(2, payment(2, 1.24, "d")).await,
        Err(PaymentError::Storage)
    ));
    let open = store.detail(2, 2).await?;
    assert!(open.payments.is_empty());
    assert_eq!(open.invoice.unwrap().amount_due, 1.235);
    sqlx::raw_sql("DROP DATABASE threedecimalinvoices")
        .execute(&pool)
        .await?;
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_cancelled_or_void_invoice_takes_no_payment() -> sqlx::Result<()> {
    use crate::{domain::PaymentError, payments::RecordPaymentRequest};
    let pool = sqlx::MySqlPool::connect(&fixture_url()).await?;
    let (b, other) = (9_603_001_i64, 9_603_002_i64);
    let clean = format!("DELETE FROM finance_payments WHERE business_id IN ({b},{other}); DELETE FROM finance_invoices WHERE business_id IN ({b},{other})");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    // The highest id goes first, so no automatic id of another test falls between them.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES
        ({other}1,{other},{other},'1','B','sent','2026-01-01','2026-01-10',10,0,10,'USD'),
        ({b}3,{b},{b},'3','A','sent','2026-01-01','2026-01-10',10,0,10,'USD'),
        ({b}2,{b},{b},'2','A','void','2026-01-01','2026-01-10',10,0,10,'USD'),
        ({b}1,{b},{b},'1','A','cancelled','2026-01-01','2026-01-10',10,0,10,'USD');
        INSERT INTO finance_payments(owner_id,business_id,invoice_id,amount,currency,payment_date,method,reference) VALUES
        ({b},{b},{b}1,4,'USD','2026-01-02','card','before')")))
        .execute(&pool).await?;
    let s = Store(pool.clone());
    let payment = |invoice_id, reference: &str| RecordPaymentRequest {
        invoice_id,
        amount: 4.,
        currency: "USD".into(),
        method: "card".into(),
        payment_date: "2026-01-03".into(),
        reference: reference.into(),
        notes: String::new(),
    };
    for closed in [b * 10 + 1, b * 10 + 2] {
        assert!(matches!(
            s.pay(b, payment(closed, "after")).await,
            Err(PaymentError::Closed)
        ));
    }
    assert!(matches!(
        s.pay(b, payment(other * 10 + 1, "after")).await,
        Err(PaymentError::Missing)
    ));
    // Less than half a cent would save a payment of 0.00.
    let mut nothing = payment(b * 10 + 3, "nothing");
    nothing.amount = 0.004;
    assert!(matches!(
        s.pay(b, nothing).await,
        Err(PaymentError::Nothing)
    ));
    // Sending again what was recorded before the cancellation finds that payment.
    s.pay(b, payment(b * 10 + 1, "before")).await.unwrap();
    s.pay(b, payment(b * 10 + 3, "after")).await.unwrap();
    let invoices: Vec<(i64, String, String, String)> = sqlx::query_as("SELECT id,status,CAST(amount_paid AS CHAR),CAST(amount_due AS CHAR) FROM finance_invoices WHERE business_id IN (?,?) ORDER BY id")
        .bind(b).bind(other).fetch_all(&pool).await?;
    let row =
        |id, status: &str, paid: &str, due: &str| (id, status.into(), paid.into(), due.into());
    assert_eq!(
        invoices,
        [
            row(b * 10 + 1, "cancelled", "0.00", "10.00"),
            row(b * 10 + 2, "void", "0.00", "10.00"),
            row(b * 10 + 3, "partial", "4.00", "6.00"),
            row(other * 10 + 1, "sent", "0.00", "10.00"),
        ]
    );
    let payments: Vec<(i64, String)> = sqlx::query_as(
        "SELECT invoice_id,reference FROM finance_payments WHERE business_id IN (?,?) ORDER BY id",
    )
    .bind(b)
    .bind(other)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        payments,
        [
            (b * 10 + 1, "before".to_string()),
            (b * 10 + 3, "after".to_string())
        ]
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}

struct OneBusiness;
#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for OneBusiness {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn an_invoice_with_a_payment_keeps_its_status() -> sqlx::Result<()> {
    use onion_identity::{application::IdentityService, infrastructure::IdentityRepository};
    use onion_platform::{
        auth::AuthUser,
        authorization::{EffectiveAccess, EffectiveAppAccess, APP_FINANCE},
        backplane::Backplane,
    };
    use std::{sync::Arc, time::Duration};
    use tower::ServiceExt;

    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (b, other) = (9_604_001_i64, 9_604_002_i64);
    let run = |sql: String| {
        let pool = pool.clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.as_str()))
                .execute(&pool)
                .await
        }
    };
    let clean = format!(
        "DELETE FROM hub_notifications WHERE business_id IN ({b},{other});
        DELETE FROM finance_payments WHERE business_id IN ({b},{other});
        DELETE FROM finance_invoices WHERE business_id IN ({b},{other})"
    );
    run(clean.clone()).await?;
    // The highest id goes first, so no automatic id of another test falls between them.
    let mut rows = vec![format!(
        "({other}1,{other},{other},'1','B','partial','2026-01-01','2026-01-10',10,4,6,'USD')"
    )];
    for (n, status, paid) in [
        (5, "cancelled", 4),
        (4, "sent", 0),
        (3, "overdue", 4),
        (2, "paid", 10),
        (1, "partial", 4),
    ] {
        rows.push(format!(
            "({b}{n},{b},{b},'{n}','A','{status}','2026-01-01','2026-01-10',10,{paid},{},'USD')",
            10 - paid
        ));
    }
    run(format!("INSERT INTO finance_invoices(id,owner_id,business_id,invoice_number,client_name,status,issue_date,due_date,total,amount_paid,amount_due,currency) VALUES {}", rows.join(","))).await?;
    for id in [format!("{b}1"), format!("{b}4")] {
        run(format!("INSERT INTO hub_notifications(owner_id,business_id,user_id,app,event_type,title,subject_type,subject_id,needs_action) VALUES({b},{b},{b},'finance','finance.invoice.overdue','Invoice overdue','finance_invoice',{id},1)")).await?;
    }

    let identity = Arc::new(IdentityService::new(
        IdentityRepository::new(pool.clone()),
        "test",
        Duration::from_secs(60),
    ));
    let backplane = Arc::new(Backplane::from_env().unwrap());
    let router = crate::api::router(Arc::new(crate::application::Invoices {
        inbox: onion_notifications::application::Inbox::new(
            Arc::new(onion_notifications::infrastructure::SqlxInbox(pool.clone())),
            identity.clone(),
            backplane.clone(),
        ),
        identity,
        backplane,
        tenant: Arc::new(OneBusiness),
        store: Store(pool.clone()),
    }))
    .layer(axum::Extension(AuthUser {
        user_id: b,
        business_id: b,
        effective_access: Some(EffectiveAccess {
            business_id: b,
            is_owner: true,
            apps: vec![EffectiveAppAccess {
                app_id: APP_FINANCE.into(),
                licensed: true,
                has_access: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    }));
    let change = |id: String, to: &'static str| {
        let request =
            axum::http::Request::patch(format!("/finance/invoices/v1/invoices/{id}/status"))
                .header("content-type", "application/json")
                .body(axum::body::Body::from(format!("{{\"status\":\"{to}\"}}")))
                .unwrap();
        let answer = router.clone().oneshot(request);
        async move {
            let answer = answer.await.unwrap();
            let status = answer.status().as_u16();
            let body = axum::body::to_bytes(answer.into_body(), 4096)
                .await
                .unwrap();
            (status, String::from_utf8(body.to_vec()).unwrap())
        }
    };
    let open_notices = || async {
        sqlx::query_scalar::<_, i64>("SELECT subject_id FROM hub_notifications WHERE business_id=? AND resolved_at IS NULL ORDER BY subject_id")
            .bind(b).fetch_all(&pool).await
    };

    const HAS_PAYMENT: &str = "This invoice has a payment and cannot be voided.";
    const LIFECYCLE: &str = "Invoice lifecycle does not allow this change";
    for (n, to, message) in [
        (1, "void", HAS_PAYMENT),
        (1, "cancelled", HAS_PAYMENT),
        (1, "overdue", LIFECYCLE),
        (1, "sent", LIFECYCLE),
        (2, "void", HAS_PAYMENT),
        (3, "cancelled", HAS_PAYMENT),
        (5, "void", LIFECYCLE),
    ] {
        let (status, body) = change(format!("{b}{n}"), to).await;
        assert_eq!(status, 409, "{n} {to}: {body}");
        assert!(body.contains(message), "{n} {to}: {body}");
    }
    assert_eq!(change(format!("{other}1"), "void").await.0, 404);
    assert_eq!(open_notices().await?, [b * 10 + 1, b * 10 + 4]);

    // Without a payment it is voided, and its overdue notice is done.
    assert_eq!(change(format!("{b}4"), "void").await.0, 200);
    assert_eq!(open_notices().await?, [b * 10 + 1]);
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT status FROM finance_invoices WHERE business_id IN (?,?) ORDER BY id",
    )
    .bind(b)
    .bind(other)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        kept,
        ["partial", "paid", "overdue", "void", "cancelled", "partial"]
    );
    run(clean).await?;
    Ok(())
}

#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn the_overdue_filter_lists_every_invoice_past_its_date_with_money_left() -> sqlx::Result<()>
{
    let pool = sqlx::MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let (b, other) = (9_607_001_i64, 9_607_002_i64);
    let clean = format!("DELETE FROM finance_invoices WHERE business_id IN ({b},{other})");
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    let today = onion_platform::invoices::today(b);
    let mut rows = vec![format!(
        "({other},{other},8,'other','A','sent','2026-01-01','2026-01-01',9,9)"
    )];
    for status in [
        "draft",
        "sent",
        "viewed",
        "partial",
        "paid",
        "overdue",
        "cancelled",
        "void",
    ] {
        for (day, due) in [
            ("yesterday", today.pred_opt().unwrap()),
            ("today", today),
            ("tomorrow", today.succ_opt().unwrap()),
        ] {
            for left in ["0.00", "0.01"] {
                rows.push(format!("({b},{b},IF('{status}'='viewed',8,9),'{status} {day} {left}','A','{status}','2026-01-01','{due}',9,{left})"));
            }
        }
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices(owner_id,business_id,customer_id,invoice_number,client_name,status,issue_date,due_date,total,amount_due) VALUES {}", rows.join(","))))
        .execute(&pool).await?;
    let s = Store(pool.clone());
    let numbers = |page: &crate::wire::ListInvoicesResponse| {
        page.invoices
            .iter()
            .map(|i| i.invoice_number.clone())
            .collect::<Vec<_>>()
    };
    let ask = |status: &str| ListInvoicesRequest {
        status: status.into(),
        page_size: 100,
        ..Default::default()
    };
    let late = ["sent", "viewed", "partial", "overdue"].map(|s| format!("{s} yesterday 0.01"));

    let all = s.list(b, ask("")).await?;
    assert_eq!(all.invoices.len(), 48);
    for invoice in &all.invoices {
        let expected = late.contains(&invoice.invoice_number);
        assert_eq!(
            invoice.overdue,
            Some(expected),
            "{}",
            invoice.invoice_number
        );
        let detail = s.detail(b, invoice.id).await?.invoice.unwrap();
        assert_eq!(detail.overdue, Some(expected), "{}", invoice.invoice_number);
        assert_eq!(detail.status, invoice.status);
        let json = serde_json::to_value(invoice).unwrap();
        assert_eq!(json["overdue"], serde_json::json!(expected));
    }

    let overdue = s.list(b, ask("overdue")).await?;
    assert_eq!(numbers(&overdue), late);
    let dashboard = onion_finance_reports::infrastructure::Store(pool.clone())
        .dashboard(b, today)
        .await?;
    assert_eq!(dashboard.overdue_invoice_count, 4);
    let mut paged = Vec::new();
    for (page, more) in [(1, true), (2, false)] {
        let part = s
            .list(
                b,
                ListInvoicesRequest {
                    page,
                    page_size: 3,
                    ..ask("overdue")
                },
            )
            .await?;
        assert_eq!(part.has_more, more);
        paged.extend(numbers(&part));
    }
    assert_eq!(paged, late);
    let customer = ListInvoicesRequest {
        customer_id: Some(8),
        ..ask("overdue")
    };
    assert_eq!(numbers(&s.list(b, customer).await?), late[1..2]);
    let search = ListInvoicesRequest {
        search: late[2].clone(),
        ..ask("overdue")
    };
    assert!(numbers(&s.list(b, search).await?).contains(&late[2]));
    // Reconcile reads the sent ones, late or not.
    let sent = s.list(b, ask("sent")).await?;
    assert_eq!(sent.invoices.len(), 6);
    assert!(numbers(&sent).contains(&late[0]));
    sqlx::raw_sql(sqlx::AssertSqlSafe(clean.as_str()))
        .execute(&pool)
        .await?;
    Ok(())
}
