//! Bills the till opens: a delivery on account at the POS Register leaves an
//! open bill for its supplier.

use chrono::NaiveDate;
use sqlx::MySqlConnection;

/// The source of a bill a POS Register entry opened.
pub const SOURCE_REGISTER_ENTRY: &str = "pos_register_entry";

/// A bill a delivery on account opens for its supplier.
pub struct TillBill<'a> {
    pub business_id: i64,
    /// The Register entry the bill came from; one bill per entry.
    pub entry_id: i64,
    pub supplier_id: Option<i64>,
    pub supplier_name: &'a str,
    pub purchase_order_id: Option<i64>,
    /// The amount, as a decimal with at most two places.
    pub amount: &'a str,
    pub currency: &'a str,
    pub due_date: NaiveDate,
    /// The supplier's invoice number.
    pub reference: Option<&'a str>,
    /// The invoice photo.
    pub attachment_url: Option<&'a str>,
    pub description: &'a str,
}

fn text(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Opens the bill of a Register entry and returns its id. Call it only inside
/// the entry's own insert transaction, after the insert, so the bill and the
/// entry are recorded together and a retried entry, a duplicate before it gets
/// here, opens none. The bill's source key refuses a second bill for the same
/// entry.
pub async fn create_from_register(
    conn: &mut MySqlConnection,
    bill: &TillBill<'_>,
) -> sqlx::Result<i64> {
    let result = sqlx::query(
        "INSERT INTO finance_bills \
           (owner_id, business_id, supplier_id, supplier_name, purchase_order_id, amount, \
            currency, due_date, status, description, source_type, source_id, reference, \
            attachment_url) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'pending', NULLIF(?, ''), ?, ?, ?, ?)",
    )
    .bind(bill.business_id)
    .bind(bill.business_id)
    .bind(bill.supplier_id)
    .bind(bill.supplier_name.trim())
    .bind(bill.purchase_order_id)
    .bind(bill.amount)
    .bind(bill.currency)
    .bind(bill.due_date)
    .bind(bill.description.trim())
    .bind(SOURCE_REGISTER_ENTRY)
    .bind(bill.entry_id)
    .bind(text(bill.reference))
    .bind(text(bill.attachment_url))
    .execute(conn)
    .await?;
    i64::try_from(result.last_insert_id()).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

/// Gives the bill a Register entry opened the invoice photo taken after it,
/// unless the bill has one already.
pub async fn attach_from_register(
    conn: &mut MySqlConnection,
    business_id: i64,
    entry_id: i64,
    attachment_url: &str,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE finance_bills SET attachment_url = ? \
         WHERE business_id = ? AND source_type = ? AND source_id = ? \
           AND (attachment_url IS NULL OR attachment_url = '')",
    )
    .bind(attachment_url)
    .bind(business_id)
    .bind(SOURCE_REGISTER_ENTRY)
    .bind(entry_id)
    .execute(conn)
    .await?;
    Ok(())
}
