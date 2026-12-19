use crate::wire::UpdateRecurringInvoiceBody;
use chrono::{Days, Months, NaiveDate};
use onion_platform::dates::parse_date_strict;
pub fn normalize(
    mut f: UpdateRecurringInvoiceBody,
) -> Result<UpdateRecurringInvoiceBody, &'static str> {
    if f.template_invoice_id.is_some_and(|id| id <= 0) {
        return Err("template_invoice_id must be greater than zero");
    }
    f.frequency = f.frequency.trim().into();
    if f.frequency.is_empty() {
        return Err("frequency is required");
    }
    f.next_invoice_date = f.next_invoice_date.trim().into();
    if parse_date_strict(&f.next_invoice_date).is_none() {
        return Err("next_invoice_date must be in YYYY-MM-DD format");
    }
    if let Some(end) = &mut f.end_date {
        *end = end.trim().into();
        if !end.is_empty() && parse_date_strict(end).is_none() {
            return Err("end_date must be in YYYY-MM-DD format");
        }
    }
    Ok(f)
}
pub fn advance(date: NaiveDate, frequency: &str) -> Option<NaiveDate> {
    match frequency {
        "weekly" => date.checked_add_days(Days::new(7)),
        "monthly" => date.checked_add_months(Months::new(1)),
        "quarterly" => date.checked_add_months(Months::new(3)),
        "yearly" => date.checked_add_months(Months::new(12)),
        _ => None,
    }
}
