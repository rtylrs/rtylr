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
        "correct" => (),
        _ => {
            return Err(Failure::Invalid(format!(
                "invalid review: unknown action {:?}",
                f.action
            )))
        }
    }
    for (key, v, max, required) in [
        ("description", &mut f.description, 500, true),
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
    let approved = match e.review_status.as_deref() {
        Some("pending") => false,
        Some("approved") => true,
        _ => return Err(Failure::Stale),
    };
    let version = e.review_version.ok_or(Failure::Storage)?;
    let mut next = e.clone();
    let mut amount = old.amount;
    let correct = f.action == "correct";
    if correct {
        next.category_id = f.category_id;
        next.description = f.description.unwrap_or_default();
        next.vendor = f.vendor.unwrap_or_default();
        next.reference = f.reference;
        if let Some(rate) = f.exchange_rate {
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
    if approved
        && !changed
        && old.reason == f.reason
        && (version == expected || expected.checked_add(1) == Some(version))
    {
        return Ok(None);
    }
    if version != expected {
        return Err(Failure::Stale);
    }
    if needs_rate(&next, &base) {
        return Err(Failure::Unvalued);
    }
    if !correct && approved {
        return Ok(None);
    }
    if correct && !changed {
        return Err(Failure::Unchanged);
    }
    next.status = "approved".into();
    next.review_status = Some("approved".into());
    next.review_version = Some(version.checked_add(1).ok_or(Failure::Storage)?);
    Ok(Some(Record {
        expense: next,
        amount,
        paid: old.paid,
        reason: f.reason,
    }))
}
