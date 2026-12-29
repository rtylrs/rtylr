use crate::{application::BillsService, infrastructure::SqlxBillRepository};
use std::sync::Arc;

struct Tenant;

#[test]
fn payment_cutoff_is_midnight_in_the_business_timezone() {
    use crate::domain::{validate_payment_date, BillError};
    let now = "2026-04-12T21:00:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap();
    for (zone, date) in [
        ("Asia/Beirut", "2026-04-13"),
        ("America/New_York", "2026-04-12"),
        ("", "2026-04-12"),
        ("invalid", "2026-04-12"),
    ] {
        let today = date.parse::<chrono::NaiveDate>().unwrap();
        assert_eq!(validate_payment_date(today, zone, now), Ok(()));
        assert_eq!(
            validate_payment_date(today.succ_opt().unwrap(), zone, now),
            Err(BillError::FuturePaymentDate)
        );
    }
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn records_only_the_open_balance_once_in_the_bills_business() -> sqlx::Result<()> {
    // Shadow the expense fixture on each connection used by the concurrent settlements.
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query(
                    "CREATE TEMPORARY TABLE businesses (id BIGINT PRIMARY KEY, timezone VARCHAR(64))",
                )
                .execute(&mut *conn)
                .await?;
                sqlx::query("INSERT INTO businesses (id,timezone) VALUES (72,'Asia/Beirut')")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect("mysql://root:fixture@127.0.0.1:33306/expenses")
        .await?;
    let today = chrono::Utc::now()
        .with_timezone(&chrono_tz::Asia::Beirut)
        .date_naive();
    let id = sqlx::query(
        "INSERT INTO finance_bills(owner_id,business_id,amount,amount_paid,currency,due_date) \
         VALUES(71,72,100.50,20.25,'EUR','2026-04-30')",
    )
    .execute(&pool)
    .await?
    .last_insert_id() as i64;
    let service = BillsService::new(
        Arc::new(SqlxBillRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let input = crate::domain::BillInput {
        amount_cents: 10050,
        currency: "EUR".into(),
        status: "paid".into(),
        payment: Some(("bank_transfer".into(), today)),
        ..Default::default()
    };
    assert!(service.update(73, id, &input).await.is_err());
    let future = crate::domain::BillInput {
        payment: Some(("bank_transfer".into(), today.succ_opt().unwrap())),
        ..input.clone()
    };
    assert_eq!(
        service.update(72, id, &future).await,
        Err(crate::domain::BillError::FuturePaymentDate)
    );
    let (a, b) = tokio::join!(service.update(72, id, &input), service.update(72, id, &input));
    assert_ne!(a.is_ok(), b.is_ok());
    let records: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT p.method,CAST(p.paid_on AS CHAR),CAST(p.amount AS CHAR) \
         FROM finance_bill_payments p JOIN finance_bills b \
         ON b.business_id=p.business_id AND b.id=p.bill_id \
         WHERE p.business_id=72 AND p.bill_id=? AND p.owner_id=71 AND p.currency='EUR' \
         AND p.applied_amount=p.amount AND b.status='paid' AND b.amount_paid=b.amount",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;
    assert_eq!(
        records,
        vec![("bank_transfer".into(), today.to_string(), "80.25".into())]
    );
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance and ERP schemas"]
async fn supplier_bills_link_only_within_the_business() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/expenses").await?;
    let supplier = sqlx::query(
        "INSERT INTO erp_suppliers(owner_id,business_id,name) VALUES(731,731,'Paper House')",
    )
    .execute(&pool)
    .await?
    .last_insert_id() as i64;
    let service = BillsService::new(Arc::new(SqlxBillRepository::new(pool)), Arc::new(Tenant));
    let input = crate::domain::BillInput {
        supplier_id: supplier,
        supplier_name: "Paper House".into(),
        amount_cents: 7500,
        due_date: "2026-05-01".into(),
        ..Default::default()
    };
    assert_eq!(
        service.create(732, &input).await,
        Err(crate::domain::BillError::ReferenceNotFound)
    );
    let id = service.create(731, &input).await.unwrap();
    let bill = service.get_bill(731, id).await.unwrap();
    assert_eq!(bill.supplier_id, supplier);
    assert_eq!(bill.supplier_name, "Paper House");
    Ok(())
}

#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for Tenant {
    async fn resolve_business_id(&self, business_id: i64, _: i64) -> Result<i64, String> {
        Ok(business_id)
    }
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn filtered_pages_keep_order_and_business() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/quotes").await?;
    sqlx::query("INSERT INTO finance_bills(id,owner_id,business_id,supplier_id,purchase_order_id,amount,due_date) VALUES
        (1,1,1,7,70,10,'2026-03-01'),(2,1,1,7,NULL,10,'2026-01-01'),(3,1,1,8,70,10,'2026-01-01'),
        (4,1,1,7,70,10,'2026-01-01'),(5,1,1,NULL,NULL,10,'2026-01-01'),(6,2,2,7,70,10,'2026-01-01')")
        .execute(&pool).await?;
    let service = BillsService::new(Arc::new(SqlxBillRepository::new(pool)), Arc::new(Tenant));
    for (supplier, order, page, size, ids, more) in [
        (Some(7), None, 1, 2, vec![2, 4], true),
        (Some(7), None, 2, 2, vec![1], false),
        (Some(7), None, 1, 3, vec![2, 4, 1], false),
        (Some(7), None, 9, 2, vec![], false),
        (None, Some(70), 1, 50, vec![3, 4, 1], false),
        (Some(7), Some(70), 1, 50, vec![4, 1], false),
        (None, None, 1, 50, vec![2, 3, 4, 5, 1], false),
    ] {
        let result = service
            .list_filtered_page(1, supplier, order, page, size)
            .await
            .unwrap();
        assert_eq!(result.bills.iter().map(|b| b.id).collect::<Vec<_>>(), ids);
        assert_eq!(result.has_more, more);
        assert!(result.bills.iter().all(|b| b.created_at.is_some()));
    }
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn lira_sized_bills_keep_their_amount_and_total() -> sqlx::Result<()> {
    // Leave the quotes database's fixed bill IDs to the pagination test.
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/expenses").await?;
    sqlx::query("DELETE FROM finance_bills WHERE business_id IN (31, 32)")
        .execute(&pool)
        .await?;
    let service = BillsService::new(Arc::new(SqlxBillRepository::new(pool)), Arc::new(Tenant));
    let bill = |amount_cents| crate::domain::BillInput {
        amount_cents,
        currency: "LBP".into(),
        due_date: "2026-12-31".into(),
        ..Default::default()
    };
    // 150,000,000.00 overflowed decimal(10,2); 2,000,000,000,000.00 was cut
    // to 999,999,999,999.99 by the total's DECIMAL(14,2) cast.
    let small = service.create(31, &bill(15_000_000_000)).await.unwrap();
    let large = service
        .create(31, &bill(200_000_000_000_000))
        .await
        .unwrap();
    service.create(32, &bill(100)).await.unwrap();
    assert_eq!(
        service.get_bill(31, small).await.unwrap().amount_cents,
        15_000_000_000
    );
    assert_eq!(
        service.get_bill(31, large).await.unwrap().amount_cents,
        200_000_000_000_000
    );
    assert_eq!(
        service.sum_by_status(31, "pending").await.unwrap(),
        200_015_000_000_000
    );
    assert_eq!(service.sum_by_status(32, "pending").await.unwrap(), 100);
    Ok(())
}

#[tokio::test]
#[ignore = "isolated Finance schema"]
async fn bills_kept_with_three_decimals_are_read_or_refused_never_zero() -> sqlx::Result<()> {
    let url = "mysql://root:fixture@127.0.0.1:33306/quotes";
    sqlx::raw_sql(
        "DROP DATABASE IF EXISTS threedecimalbills; CREATE DATABASE threedecimalbills;
        CREATE TABLE threedecimalbills.finance_bills LIKE finance_bills;
        ALTER TABLE threedecimalbills.finance_bills MODIFY amount decimal(19,3) NOT NULL;
        INSERT INTO threedecimalbills.finance_bills(id,owner_id,business_id,amount,due_date,status) VALUES
        (1,41,41,100,'2026-01-01','pending'),(2,41,41,0.25,'2026-01-02','pending'),(3,42,42,1.235,'2026-01-01','pending')",
    )
    .execute(&sqlx::MySqlPool::connect(url).await?)
    .await?;
    let options: sqlx::mysql::MySqlConnectOptions = url.parse()?;
    let pool = sqlx::MySqlPool::connect_with(options.database("threedecimalbills")).await?;
    let service = BillsService::new(
        Arc::new(SqlxBillRepository::new(pool.clone())),
        Arc::new(Tenant),
    );
    let page = service
        .list_filtered_page(41, None, None, 1, 50)
        .await
        .unwrap();
    assert_eq!(
        page.bills
            .iter()
            .map(|bill| bill.amount_cents)
            .collect::<Vec<_>>(),
        [10_000, 25]
    );
    assert_eq!(service.sum_by_status(41, "pending").await.unwrap(), 10_025);
    assert_eq!(service.sum_by_status(41, "paid").await.unwrap(), 0);
    // Bills are counted in hundredths, so this one has no true value to show.
    assert!(service.get_bill(42, 3).await.is_err());
    assert!(service
        .list_filtered_page(42, None, None, 1, 50)
        .await
        .is_err());
    assert!(service.sum_by_status(42, "pending").await.is_err());
    sqlx::raw_sql("DROP DATABASE threedecimalbills")
        .execute(&pool)
        .await?;
    Ok(())
}
