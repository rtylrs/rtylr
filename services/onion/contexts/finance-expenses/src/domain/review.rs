use crate::wire::{Expense, ReviewRegisterExpenseBody};
use onion_pos_orders::domain::cash::Quotes;
use onion_pos_sessions::domain::CurrencyAmount;

#[derive(Debug)]
pub enum Failure {
    Missing,
    Invalid(String),
    Rate,
    Category,
    NotRegister,
    Stale,
    Rejected,
    NotRejected,
    Settled,
    WrittenOff,
    Voided,
    Account,
    Unvalued,
    Unneeded,
    Unchanged,
    Storage,
}
impl From<sqlx::Error> for Failure {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub fn normalize(mut f: ReviewRegisterExpenseBody) -> Result<ReviewRegisterExpenseBody, Failure> {
    match f.action.as_str() {
        "confirm" => {
            return Ok(ReviewRegisterExpenseBody {
                action: f.action,
                review_version: f.review_version,
                ..Default::default()
            })
        }
        "reject" | "settle" | "write_off" => {
            let write_off = f.action == "write_off";
            f = ReviewRegisterExpenseBody {
                account_id: f.account_id.filter(|n| *n != 0 && f.action == "settle"),
                exchange_rate: f.exchange_rate.filter(|_| write_off),
                action: f.action,
                review_version: f.review_version,
                reason: f.reason,
                ..Default::default()
            }
        }
        "correct" => f.account_id = None,
        _ => {
            return Err(Failure::Invalid(format!(
                "invalid review: unknown action {:?}",
                f.action
            )))
        }
    }
    let described = f.action == "correct";
    for (key, v, max, required) in [
        ("description", &mut f.description, 500, described),
        ("vendor", &mut f.vendor, 255, false),
        ("reference", &mut f.reference, 100, false),
        ("reason", &mut f.reason, 255, true),
    ] {
        let s = v.as_deref().unwrap_or_default().trim();
        if required && s.is_empty() {
            return Err(Failure::Invalid(format!(
                "invalid review: {key} is required"
            )));
        }
        if s.chars().count() > max {
            return Err(Failure::Invalid(format!(
                "invalid review: {key} is longer than {max} characters"
            )));
        }
        *v = (!s.is_empty()).then(|| s.to_owned());
    }
    f.category_id = f.category_id.filter(|n| *n > 0);
    f.exchange_rate = f.exchange_rate.filter(|s| !s.trim().is_empty());
    if !Quotes::valid_till_rate(f.exchange_rate.as_deref()) {
        return Err(Failure::Rate);
    }
    Ok(f)
}
pub fn needs_rate(e: &Expense, base: &str) -> bool {
    e.original_currency.is_some() && !e.currency.eq_ignore_ascii_case(base)
}
/// What was paid from the drawer, whatever the expense was valued at since.
pub fn till_currency(e: &Expense) -> String {
    let code = e.original_currency.as_deref().unwrap_or(&e.currency).trim();
    if code.is_empty() {
        "USD".into()
    } else {
        code.to_uppercase()
    }
}
/// Ledger accounts the Register posts to by itself. Money a manager got back
/// outside the till never lands in one of them.
pub fn kept_by_register(code: &str) -> bool {
    let code = code.trim();
    matches!(code, "1090" | "1210") || code.starts_with("1050-") || code.starts_with("1060-")
}
/// Whether the action can follow the current review state. A voided entry was
/// undone at the till, so nothing is left to review.
fn allow(action: &str, review_status: Option<&str>) -> Result<(), Failure> {
    let ends = matches!(action, "settle" | "write_off");
    match review_status {
        Some("pending" | "approved") if ends => Err(Failure::NotRejected),
        Some("pending" | "approved") => Ok(()),
        Some("rejected") if ends => Ok(()),
        Some("rejected") => Err(Failure::Rejected),
        Some("settled") => Err(Failure::Settled),
        Some("written_off") => Err(Failure::WrittenOff),
        Some("voided") => Err(Failure::Voided),
        _ => Err(Failure::Stale),
    }
}
pub struct Record {
    pub expense: Expense,
    pub amount: CurrencyAmount,
    pub paid: Option<CurrencyAmount>,
    pub reason: Option<String>,
}
pub fn decide(
    old: &Record,
    f: ReviewRegisterExpenseBody,
    base: String,
) -> Result<Option<Record>, Failure> {
    let e = &old.expense;
    if e.source_type.as_deref() != Some(super::REGISTER) {
        return Err(Failure::NotRegister);
    }
    allow(&f.action, e.review_status.as_deref())?;
    let approved = e.review_status.as_deref() == Some("approved");
    let version = e.review_version.ok_or(Failure::Storage)?;
    let mut next = e.clone();
    let mut amount = old.amount;
    let correct = f.action == "correct";
    let keeps = matches!(f.action.as_str(), "confirm" | "correct");
    if correct {
        next.category_id = f.category_id;
        next.description = f.description.unwrap_or_default();
        next.vendor = f.vendor.unwrap_or_default();
        next.reference = f.reference;
    }
    if correct || f.action == "write_off" {
        if let Some(rate) = f.exchange_rate {
            if !correct && !needs_rate(e, &base) {
                return Err(Failure::Unneeded);
            }
            let code = e.original_currency.as_deref().ok_or(Failure::Unneeded)?;
            let quote = Quotes {
                base: base.clone(),
                location: String::new(),
                threshold: String::new(),
                accepted: Default::default(),
            };
            let (rate, value) = quote
                .entry_rate(code, old.paid.ok_or(Failure::Storage)?, Some(&rate))
                .map_err(|_| Failure::Rate)?
                .ok_or(Failure::Rate)?;
            amount = value;
            next.amount = value.float64();
            next.exchange_rate = Some(rate.value);
            next.currency = base.clone();
        }
    }
    let changed = amount != old.amount
        || next.category_id != e.category_id
        || next.description != e.description
        || next.vendor != e.vendor
        || next.reference != e.reference
        || next.exchange_rate != e.exchange_rate
        || !next.currency.eq_ignore_ascii_case(&e.currency);
    let expected = f.review_version.ok_or(Failure::Stale)?;
    if keeps
        && approved
        && !changed
        && old.reason == f.reason
        && (version == expected || expected.checked_add(1) == Some(version))
    {
        return Ok(None);
    }
    if version != expected {
        return Err(Failure::Stale);
    }
    // Only what counts as a cost needs a value: a rejected or settled expense
    // is left out of every total.
    let counts = keeps || f.action == "write_off";
    if counts && needs_rate(&next, &base) {
        return Err(Failure::Unvalued);
    }
    if f.action == "confirm" && approved {
        return Ok(None);
    }
    if correct && !changed {
        return Err(Failure::Unchanged);
    }
    next.status = if counts { "approved" } else { "rejected" }.into();
    next.review_status = Some(
        match f.action.as_str() {
            "reject" => "rejected",
            "settle" => "settled",
            "write_off" => "written_off",
            _ => "approved",
        }
        .into(),
    );
    next.review_version = Some(version.checked_add(1).ok_or(Failure::Storage)?);
    Ok(Some(Record {
        expense: next,
        amount,
        paid: old.paid,
        reason: f.reason,
    }))
}
