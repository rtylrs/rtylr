#[derive(Debug)]
pub enum CategoryError {
    Missing,
    Taken,
    InUse,
    Storage,
}
impl From<sqlx::Error> for CategoryError {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            Self::Taken
        } else {
            Self::Storage
        }
    }
}
pub fn category_name(name: &str) -> Result<&str, &'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Category name is required");
    }
    if name.chars().count() > 255 {
        return Err("Category name is too long");
    }
    Ok(name)
}
pub const REGISTER: &str = "pos_register_entry";
pub mod review;
pub enum Change<'a> {
    Update(&'a crate::wire::CreateExpenseRequest),
    Delete,
    Status(&'a str),
}
#[derive(Debug)]
pub enum Error {
    Missing,
    Immutable,
    Category,
    Kept,
    NeedsReview,
    Reject,
    Transition,
    Storage,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub fn validate(f: &crate::wire::CreateExpenseRequest) -> Result<(), &'static str> {
    if f.amount <= 0. {
        return Err("Amount must be greater than zero");
    }
    let invalid = "expense_date must be in YYYY-MM-DD format";
    if f.expense_date.len() != 10 {
        return Err(invalid);
    }
    let date =
        chrono::NaiveDate::parse_from_str(&f.expense_date, "%Y-%m-%d").map_err(|_| invalid)?;
    if f.expense_date == "0001-01-01" {
        return Err("expense_date is required");
    }
    if date > chrono::Utc::now().date_naive() + chrono::Days::new(1) {
        return Err("expense_date must not be in the future");
    }
    if f.description.trim().is_empty() {
        return Err("description is required");
    }
    if f.currency.len() != 3 {
        return Err("currency must be a 3-letter ISO code");
    }
    if !matches!(
        f.payment_method.as_str(),
        "" | "cash" | "card" | "bank_transfer" | "whish" | "omt" | "other"
    ) {
        return Err("payment_method must be one of cash, card, bank_transfer, whish, omt or other");
    }
    Ok(())
}
