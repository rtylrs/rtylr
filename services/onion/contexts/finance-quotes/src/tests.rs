use crate::{
    application::QuoteRepository,
    domain::QuoteError,
    infrastructure::{pos::apply_charge_payload, SqlxQuoteRepository},
};

type Line = (i64, String, String, String, String, String, String, String);
async fn lines(pool: &sqlx::MySqlPool, invoice: i64) -> sqlx::Result<Vec<Line>> {
    sqlx::query_as("SELECT CAST(sort_order AS SIGNED),description,CAST(quantity AS CHAR),COALESCE(unit,''),CAST(unit_price AS CHAR),CAST(tax_rate AS CHAR),CAST(discount_pct AS CHAR),CAST(total AS CHAR) FROM finance_invoice_items WHERE invoice_id=? ORDER BY id")
        .bind(invoice).fetch_all(pool).await
}
fn line(sort: i64, name: &str, [qty, price, tax, discount, total]: [&str; 5]) -> Line {
    let s = String::from;
    let unit = s("unit");
    (
        sort,
        s(name),
        s(qty),
        unit,
        s(price),
        s(tax),
        s(discount),
        s(total),
    )
}

#[tokio::test]
#[ignore = "isolated Finance and CRM schemas"]
async fn quotes_and_account_orders_copy_every_line_to_the_invoice() -> sqlx::Result<()> {
    let pool = sqlx::MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/quotes").await?;
    sqlx::raw_sql(r#"INSERT INTO finance_quotes(id,owner_id,business_id,customer_name,items,subtotal,total) VALUES
        (10,1,1,'Example','[{"description":"Setup","quantity":2,"unit_price":5.5,"tax_rate":10,"discount_pct":5},{"name":"Visit","price":4,"tax":1,"discount":2,"total":3.5},null]',14.5,14.5),
        (11,1,1,'Empty','[]',0,0);
        INSERT INTO finance_quotes(id,owner_id,business_id,customer_name,items,subtotal,total) VALUES(12,2,2,'Other','[]',0,0);
        CREATE TABLE businesses(id BIGINT PRIMARY KEY,currency VARCHAR(10));
        INSERT INTO businesses VALUES(1,'aed'),(2,'');
        INSERT INTO crm_customers(id,owner_id,business_id,first_name) VALUES(9,1,1,'Example')"#).execute(&pool).await?;
    let quotes = SqlxQuoteRepository::new(pool.clone());
    assert_eq!(quotes.list(1, 10, 0).await.unwrap().len(), 2);
    let invoice = quotes.convert_to_invoice(1, 10).await.unwrap();
    assert_eq!(
        lines(&pool, invoice).await?,
        [
            line(0, "Setup", ["2.000", "5.50", "10.00", "5.00", "11.00"]),
            line(1, "Visit", ["1.000", "4.00", "1.00", "2.00", "3.50"]),
            line(2, "", ["1.000", "0.00", "0.00", "0.00", "0.00"]),
        ]
    );
    assert_eq!(
        quotes.convert_to_invoice(1, 10).await,
        Err(QuoteError::AlreadyConverted)
    );
    let empty = quotes.convert_to_invoice(1, 11).await.unwrap();
    assert!(lines(&pool, empty).await?.is_empty());
    let other = quotes.convert_to_invoice(2, 12).await.unwrap();
    for (id, currency) in [(invoice, "AED"), (empty, "AED"), (other, "USD")] {
        let saved: String = sqlx::query_scalar("SELECT currency FROM finance_invoices WHERE id=?")
            .bind(id)
            .fetch_one(&pool)
            .await?;
        assert_eq!(saved, currency);
    }

    let charge = r#"{"customer_id":9,"order_number":"A1","charged_on":"2026-01-02","subtotal":"7.50","total":"7.50",
        "lines":[{"description":"Tea","quantity":"1.5","unit_price":"3","total":"4.50"},{"description":"Cake","quantity":"1","unit_price":"3","total":"3"}]}"#;
    apply_charge_payload(&pool, 1, 77, charge).await?;
    apply_charge_payload(&pool, 1, 77, charge).await?;
    let (invoice,): (i64,) = sqlx::query_as(
        "SELECT id FROM finance_invoices WHERE business_id=1 AND source_type='pos_order' AND source_id=77",
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        lines(&pool, invoice).await?,
        [
            line(0, "Tea", ["1.500", "3.00", "0.00", "0.00", "4.50"]),
            line(1, "Cake", ["1.000", "3.00", "0.00", "0.00", "3.00"]),
        ]
    );
    Ok(())
}
