//! Which invoices are late: one rule for the invoice list, the Finance dashboard,
//! the project panel and the till. The stored status alone never says it.
use chrono::NaiveDate;

macro_rules! open {
    () => {
        "status IN ('sent','viewed','partial','overdue') AND amount_due>0"
    };
}

/// An issued invoice with something left to pay.
pub const OPEN: &str = open!();
/// `OPEN` and past its due date. Bind the day from [`today`].
pub const LATE: &str = concat!("(", open!(), " AND due_date<?)");

/// The day a business's due dates are compared with. UTC for every business for now.
pub fn today(_business: i64) -> NaiveDate {
    chrono::Utc::now().date_naive()
}
