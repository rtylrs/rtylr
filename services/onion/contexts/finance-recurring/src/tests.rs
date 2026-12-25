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

async fn pool() -> sqlx::Result<sqlx::MySqlPool> {
    sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/recurring").await
}

/// A template for business `b`, stored with wrong totals on purpose, and a
/// monthly schedule from 2025-03-01. Returns the schedule id. The template has
/// a fixed id far from the one the concurrency test inserts, as tests run at once.
async fn schedule(
    pool: &sqlx::MySqlPool,
    b: i64,
    head: &str,
    lines: &[(&str, &str, &str)],
) -> sqlx::Result<i64> {
    let template = sqlx::query(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoices SET id={b}000,owner_id={b},business_id={b},invoice_number='T{b}',client_name='Example',issue_date='2025-02-01',due_date='2025-02-15',subtotal=5,tax_amount=5,total=5,amount_due=5,{head}")))
        .execute(pool).await?.last_insert_id();
    for (i, (quantity, price, rate)) in lines.iter().enumerate() {
        sqlx::query(sqlx::AssertSqlSafe(format!("INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit_price,tax_rate,total,sort_order) VALUES({template},'Line',{quantity},{price},{rate},1,{i})")))
            .execute(pool).await?;
    }
    Ok(sqlx::query(sqlx::AssertSqlSafe(format!("INSERT INTO finance_recurring_invoices(owner_id,business_id,template_invoice_id,frequency,next_invoice_date,is_active) VALUES({b},{b},{template},'monthly','2025-03-01',1)")))
        .execute(pool).await?.last_insert_id() as i64)
}

fn march() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2025, 3, 1).unwrap()
}

async fn draft(pool: &sqlx::MySqlPool, b: i64) -> sqlx::Result<(String, String, String, String)> {
    sqlx::query_as("SELECT CAST(subtotal AS CHAR),CAST(tax_rate AS CHAR),CAST(tax_amount AS CHAR),CAST(total AS CHAR) FROM finance_invoices WHERE business_id=? AND invoice_number LIKE 'REC-%' AND due_date='2025-03-15' AND amount_due=total")
        .bind(b).fetch_one(pool).await
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_draft_is_priced_from_the_template_lines_not_its_stored_totals() -> sqlx::Result<()> {
    let pool = pool().await?;
    // A legacy template: no discount type, and a quantity with three decimals.
    let id = schedule(
        &pool,
        41,
        "discount_type=NULL,tax_rate=0",
        &[("2.125", "8", "10"), ("1", "83", "0")],
    )
    .await?;
    Store(pool.clone()).generate(41, id, march()).await?;
    assert_eq!(
        draft(&pool, 41).await?,
        (
            "100.00".into(),
            "0.00".into(),
            "1.70".into(),
            "101.70".into()
        )
    );
    let lines: Vec<(String, String)> = sqlx::query_as("SELECT CAST(l.quantity AS CHAR),CAST(l.total AS CHAR) FROM finance_invoice_items l JOIN finance_invoices i ON i.id=l.invoice_id WHERE i.business_id=41 AND i.invoice_number LIKE 'REC-%' ORDER BY l.sort_order")
        .fetch_all(&pool).await?;
    assert_eq!(
        lines,
        vec![
            ("2.125".into(), "18.70".into()),
            ("1.000".into(), "83.00".into())
        ]
    );
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_template_with_its_rate_on_every_line_and_the_invoice_is_taxed_once() -> sqlx::Result<()>
{
    let pool = pool().await?;
    let id = schedule(
        &pool,
        42,
        "tax_rate=11",
        &[("1", "100", "11"), ("1", "50", "11")],
    )
    .await?;
    Store(pool.clone()).generate(42, id, march()).await?;
    assert_eq!(
        draft(&pool, 42).await?,
        (
            "150.00".into(),
            "0.00".into(),
            "16.50".into(),
            "166.50".into()
        )
    );
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_template_that_cannot_be_priced_pauses_its_schedule_without_a_draft() -> sqlx::Result<()>
{
    let pool = pool().await?;
    let id = schedule(
        &pool,
        43,
        "tax_rate=11",
        &[("1", "100", "11"), ("1", "50", "0")],
    )
    .await?;
    let error = Store(pool.clone())
        .generate(43, id, march())
        .await
        .unwrap_err();
    assert!(
        matches!(error, sqlx::Error::Protocol(ref m) if m == crate::infrastructure::UNPRICEABLE)
    );
    let (active, next): (bool, String) = sqlx::query_as("SELECT is_active,DATE_FORMAT(next_invoice_date,'%Y-%m-%d') FROM finance_recurring_invoices WHERE id=?")
        .bind(id).fetch_one(&pool).await?;
    assert_eq!((active, next.as_str()), (false, "2025-03-01"));
    let drafts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM finance_invoices WHERE business_id=43 AND invoice_number LIKE 'REC-%'")
        .fetch_one(&pool).await?;
    assert_eq!(drafts, 0);
    // A legacy negative discount would be a surcharge, so it pauses too.
    let id = schedule(
        &pool,
        46,
        "discount_type='fixed',discount_value=-20",
        &[("1", "100", "0")],
    )
    .await?;
    assert!(Store(pool.clone()).generate(46, id, march()).await.is_err());
    let (active, drafts): (bool, i64) = sqlx::query_as("SELECT r.is_active,(SELECT COUNT(*) FROM finance_invoices WHERE business_id=46 AND invoice_number LIKE 'REC-%') FROM finance_recurring_invoices r WHERE r.id=?")
        .bind(id).fetch_one(&pool).await?;
    assert_eq!((active, drafts), (false, 0));
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn a_schedule_cannot_draft_from_another_business_template() -> sqlx::Result<()> {
    let pool = pool().await?;
    let id = schedule(&pool, 44, "tax_rate=0", &[("1", "10", "0")]).await?;
    sqlx::query("UPDATE finance_recurring_invoices SET business_id=45,owner_id=45 WHERE id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    assert!(Store(pool.clone()).generate(45, id, march()).await.is_err());
    let drafts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM finance_invoices WHERE business_id IN (44,45) AND invoice_number LIKE 'REC-%'")
        .fetch_one(&pool).await?;
    assert_eq!(drafts, 0);
    Ok(())
}
