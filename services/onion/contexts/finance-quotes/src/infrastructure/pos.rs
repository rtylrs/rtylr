use super::{allocate_invoice_number, publish_contact};
use chrono::{Datelike, Days, NaiveDate};
use onion_platform::money::{format_cents, from_string};
use sqlx::{
    mysql::{MySqlPool, MySqlTransaction},
    MySql, QueryBuilder,
};

#[derive(serde::Deserialize)]
pub struct Charge {
    #[serde(default)]
    customer_id: i64,
    #[serde(default)]
    order_number: String,
    #[serde(default)]
    currency: String,
    charged_on: NaiveDate,
    #[serde(default = "legacy_term_days")]
    term_days: u16,
    #[serde(default)]
    subtotal: String,
    #[serde(default)]
    discount_amount: String,
    #[serde(default)]
    tax_amount: String,
    #[serde(default)]
    total: String,
    #[serde(default)]
    lines: Vec<Line>,
}

fn legacy_term_days() -> u16 {
    30
}

impl Charge {
    fn due_date(&self) -> sqlx::Result<NaiveDate> {
        if self.term_days > 365 || self.charged_on.year() < 1000 {
            return Err(invalid());
        }
        self.charged_on
            .checked_add_days(Days::new(self.term_days.into()))
            .filter(|date| date.year() <= 9999)
            .ok_or_else(invalid)
    }
}

#[derive(serde::Deserialize, Default)]
struct Line {
    #[serde(default)]
    description: String,
    #[serde(default)]
    quantity: String,
    #[serde(default)]
    unit_price: String,
    #[serde(default)]
    total: String,
}

fn invalid() -> sqlx::Error {
    sqlx::Error::Protocol("invalid POS account charge".into())
}
fn amount(raw: &str) -> sqlx::Result<String> {
    let cents = if raw.is_empty() {
        0
    } else {
        from_string(raw).filter(|v| *v >= 0).ok_or_else(invalid)?
    };
    Ok(format_cents(cents))
}

pub async fn invoice(
    tx: &mut MySqlTransaction<'_>,
    business: i64,
    order: i64,
    c: Charge,
) -> sqlx::Result<()> {
    let due_date = c.due_date().inspect_err(|error| {
        eprintln!("Invalid POS invoice terms for business {business}, order {order}: {error}");
    })?;
    if sqlx::query("SELECT id FROM finance_invoices WHERE business_id=? AND source_type='pos_order' AND source_id=?")
        .bind(business).bind(order).fetch_optional(&mut **tx).await?.is_some(){return Ok(())}
    if c.customer_id <= 0 || from_string(&c.total).unwrap_or_default() <= 0 {
        return Err(invalid());
    }
    let (name, email, address) = sqlx::query_as::<_, (String, String, String)>(
        "SELECT TRIM(CONCAT_WS(' ',first_name,last_name)),COALESCE(email,''),COALESCE(address,'')
        FROM crm_customers WHERE business_id=? AND id=? FOR SHARE",
    )
    .bind(business)
    .bind(c.customer_id)
    .fetch_one(&mut **tx)
    .await?;
    let number = allocate_invoice_number(tx, business, c.charged_on.year())
        .await
        .map_err(|e| sqlx::Error::Protocol(format!("invoice allocation: {e:?}")))?;
    let discount = amount(&c.discount_amount)?;
    let total = amount(&c.total)?;
    let result=sqlx::query("INSERT INTO finance_invoices
        (owner_id,business_id,invoice_number,client_name,client_email,client_address,customer_id,status,issue_date,due_date,currency,
        subtotal,discount_type,discount_value,discount_amount,tax_rate,tax_amount,total,amount_paid,amount_due,notes,source_type,source_id)
        VALUES (?,?,?,?,NULLIF(?,''),NULLIF(?,''),?,'sent',?,?,?,?,'fixed',?,?,0,?,?,0,?,?,'pos_order',?)")
        .bind(business).bind(business).bind(number).bind(&name).bind(&email).bind(address).bind(c.customer_id)
        .bind(c.charged_on).bind(due_date).bind(if c.currency.is_empty(){"USD"}else{&c.currency})
        .bind(amount(&c.subtotal)?).bind(&discount).bind(&discount).bind(amount(&c.tax_amount)?).bind(&total).bind(&total)
        .bind(format!("POS order {}",c.order_number)).bind(order).execute(&mut **tx).await?;
    let invoice = i64::try_from(result.last_insert_id()).map_err(|_| invalid())?;
    let mut lines = Vec::with_capacity(c.lines.len());
    for (index, line) in c.lines.into_iter().enumerate() {
        let qty = line
            .quantity
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(invalid)?;
        let price = from_string(&line.unit_price).ok_or_else(invalid)?;
        let sum = from_string(&line.total).ok_or_else(invalid)?;
        lines.push((
            index as i64,
            line.description,
            format!("{qty:.2}"),
            format_cents(price),
            format_cents(sum),
        ));
    }
    for batch in lines.chunks(500) {
        QueryBuilder::<MySql>::new("INSERT INTO finance_invoice_items(invoice_id,description,quantity,unit,unit_price,tax_rate,discount_pct,total,sort_order) ")
            .push_values(batch, |mut row, (index, description, qty, price, sum)| {
                row.push_bind(invoice)
                    .push_bind(description)
                    .push_bind(qty)
                    .push("'unit'")
                    .push_bind(price)
                    .push("0")
                    .push("0")
                    .push_bind(sum)
                    .push_bind(index);
            })
            .build()
            .execute(&mut **tx)
            .await?;
    }
    publish_contact(tx, business, "finance_invoice", invoice, &name, &email)
        .await
        .map_err(|e| sqlx::Error::Protocol(format!("invoice contact: {e:?}")))
}
pub mod payment;

/// Creates the invoice of a POS order put on account from its platform fact.
/// Idempotent per order through the invoice source unique key.
pub async fn apply_charge_payload(
    pool: &MySqlPool,
    business: i64,
    order: i64,
    payload: &str,
) -> sqlx::Result<()> {
    let charge: Charge =
        serde_json::from_str(payload).map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    let mut tx = pool.begin().await?;
    invoice(&mut tx, business, order, charge).await?;
    tx.commit().await
}
