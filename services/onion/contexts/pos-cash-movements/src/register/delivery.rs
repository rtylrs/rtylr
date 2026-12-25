//! A delivery on account: goods a supplier left on credit. No money moves; the
//! business owes the supplier, so the entry opens a Finance bill. It runs in the
//! entry's own transaction after its insert and its goods, so a retried entry is
//! a duplicate before it gets here, and the bill's own source key refuses a
//! second bill for the entry.

use super::{history, posting, CashMovement, CurrencyAmount, Failure};
use chrono::{Days, NaiveDate};
use onion_erp_suppliers::named;
use onion_finance_bills::till::{self, TillBill};
use sqlx::MySqlConnection;

pub(super) const KIND: &str = "delivery_on_account";
/// The days to pay when neither the cashier nor the supplier's terms say.
const DEFAULT_DAYS: u64 = 30;
/// The latest a bill can fall due, in days after the entry's day.
const LATEST_DAYS: u64 = 366;

/// What the entry gives its bill.
pub(super) struct Bill {
    /// The entry's exact amount, at most two decimals when drafted.
    pub amount: CurrencyAmount,
    /// The due date the cashier set, if any.
    pub due: Option<NaiveDate>,
    /// The purchase order the goods counted against. One the goods skipped
    /// (closed, another location or another supplier) is left off the bill.
    pub purchase_order: Option<i64>,
}

/// When the bill falls due: the date the cashier set, else the supplier's
/// payment terms, else [`DEFAULT_DAYS`], counted from the entry's day. A set
/// date is kept between the entry's day and [`LATEST_DAYS`] after it: the entry
/// may have been made offline, so a date out of range is moved, not refused.
fn due_date(day: NaiveDate, set: Option<NaiveDate>, terms: Option<&str>) -> NaiveDate {
    if let Some(date) = set {
        let latest = day.checked_add_days(Days::new(LATEST_DAYS)).unwrap_or(day);
        return date.clamp(day, latest);
    }
    let days = terms
        .and_then(named::payment_days)
        .and_then(|days| u64::try_from(days).ok())
        .unwrap_or(DEFAULT_DAYS);
    day.checked_add_days(Days::new(days)).unwrap_or(day)
}

/// Opens the bill of the stored entry `e` for its supplier and links it to the
/// entry. `location` and `zone` are the till's location name and the
/// business's time zone.
pub(super) async fn open_bill(
    conn: &mut MySqlConnection,
    e: &mut CashMovement,
    bill: Bill,
    location: &str,
    zone: &str,
) -> Result<(), Failure> {
    let Bill {
        amount,
        due,
        purchase_order,
    } = bill;
    let (day, note) = posting::details(e, zone)?;
    let terms = match (due, e.supplier_id) {
        (None, Some(id)) => named::payment_terms(&mut *conn, e.business_id, id).await?,
        _ => None,
    };
    let reference = e
        .reference_number
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut parts = vec![match location.trim() {
        "" => "Delivery on account".to_string(),
        at => format!("Delivery on account at {at}"),
    }];
    if let Some(number) = reference {
        parts.push(format!("Invoice {number}"));
    }
    if !note.is_empty() {
        parts.push(note);
    }
    let amount = amount.format(2);
    let id = till::create_from_register(
        &mut *conn,
        &TillBill {
            business_id: e.business_id,
            entry_id: e.id,
            supplier_id: e.supplier_id,
            supplier_name: e.supplier_name.as_deref().unwrap_or_default(),
            purchase_order_id: purchase_order,
            amount: &amount,
            currency: &e.currency,
            due_date: due_date(day, due, terms.as_deref()),
            reference,
            attachment_url: e.attachment_url.as_deref(),
            description: &parts.join(" · "),
        },
    )
    .await?;
    sqlx::query(
        "INSERT INTO pos_register_entry_links(business_id,entry_id,kind,record_id)
         VALUES(?,?,'finance_bill',?)",
    )
    .bind(e.business_id)
    .bind(e.id)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    e.bill_id = Some(id);
    // A supplier id of another business sent without a name leaves the bill
    // without a supplier. The entry may have been made offline, so it is kept,
    // and a manager is told: the till cannot pay a bill that names no one.
    if e.supplier_id.is_none() {
        history::bill_flagged(conn, e, &["bill_without_supplier"]).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bill_falls_due_on_the_set_date_else_by_the_terms_else_in_thirty_days() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let set = NaiveDate::from_ymd_opt(2027, 2, 1);
        assert_eq!(due_date(day, set, Some("Net 15")), set.unwrap());
        // A set date is kept between the entry's day and a year and a day on.
        let ymd = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        assert_eq!(due_date(day, ymd(1900, 1, 1), None), day);
        assert_eq!(due_date(day, ymd(2026, 12, 19), None), day);
        assert_eq!(
            due_date(day, ymd(9999, 12, 31), None),
            ymd(2027, 12, 21).unwrap()
        );
        assert_eq!(
            due_date(day, ymd(2027, 12, 21), None),
            ymd(2027, 12, 21).unwrap()
        );
        assert_eq!(
            due_date(day, None, Some("Net 15")),
            NaiveDate::from_ymd_opt(2027, 1, 4).unwrap()
        );
        assert_eq!(due_date(day, None, Some("Net 0")), day);
        for terms in [None, Some("Due on receipt"), Some("Net 400")] {
            assert_eq!(
                due_date(day, None, terms),
                NaiveDate::from_ymd_opt(2027, 1, 19).unwrap(),
                "{terms:?}"
            );
        }
    }
}
