use super::{trim, work::date, SalesError};
use onion_platform::money::{format_cents, from_string};
use voxie_contracts::contracts::crm::sales::v1::types::CreateContractRequest;
pub struct Terms {
    pub fields: CreateContractRequest,
    pub mrr: String,
}
impl Terms {
    pub fn parse(mut f: CreateContractRequest) -> Result<Self, SalesError> {
        let invalid = |s: &str| SalesError::Invalid(s.into());
        let cents = if f.value.trim().is_empty() {
            0
        } else {
            from_string(f.value.trim()).ok_or_else(|| invalid("value must be a decimal amount"))?
        };
        f.plan = trim(&f.plan, 255);
        f.signed_by_name = trim(&f.signed_by_name, 255);
        if f.plan.is_empty() {
            return Err(invalid("plan is required"));
        }
        f.seats = f.seats.max(1);
        if f.billing.as_deref().unwrap_or_default().is_empty() {
            f.billing = Some("monthly".into())
        }
        let monthly = match f.billing.as_deref() {
            Some("monthly") => cents,
            Some("yearly") => cents / 12,
            Some("one_time") => 0,
            _ => return Err(invalid("billing must be one_time, monthly or yearly")),
        };
        if cents < 0 {
            return Err(invalid("value cannot be negative"));
        }
        for value in [&mut f.start_date, &mut f.end_date, &mut f.signed_at] {
            if value.as_deref() == Some("") {
                *value = None
            }
            if value.as_deref().is_some_and(|s| date(s).is_none()) {
                return Err(invalid("dates must be YYYY-MM-DD"));
            }
        }
        if let (Some(start), Some(end)) = (&f.start_date, &f.end_date) {
            if end < start {
                return Err(invalid("the contract cannot end before it starts"));
            }
        }
        f.value = format_cents(cents);
        Ok(Self {
            fields: f,
            mrr: format_cents(monthly),
        })
    }
}
