use super::{trim, work::date, SalesError};
use onion_platform::money::{format_cents, from_string};
use voxie_contracts::contracts::crm::sales::v1::types::DealFields;
use voxie_contracts::contracts::crm::sales::v1::types::{
    Contract, ContractFields, CreateContractRequest, Deal,
};
pub enum Transition {
    Move(i64),
    Reopen(Option<i64>),
    Lose(String),
    Win(Option<Box<ContractFields>>),
}
#[derive(Clone, Copy)]
pub struct Board {
    pub pipeline: Option<i64>,
    pub assigned: Option<i64>,
}
pub struct Moved {
    pub changed: bool,
    pub deal: Deal,
    pub contract: Option<Contract>,
    pub pipeline: String,
    pub stage: String,
}
pub fn win_terms(f: ContractFields, d: &Deal) -> Result<super::contracts::Terms, SalesError> {
    let zero = f.value.trim().is_empty() || from_string(f.value.trim()) == Some(0);
    super::contracts::Terms::parse(CreateContractRequest {
        deal_id: Some(d.id),
        customer_id: d.customer_id,
        plan: if f.plan.is_empty() {
            d.title.clone()
        } else {
            f.plan
        },
        value: if zero { d.value.clone() } else { f.value },
        billing: Some(if f.billing.is_empty() {
            d.billing.clone()
        } else {
            f.billing
        }),
        seats: f.seats,
        start_date: f
            .start_date
            .or_else(|| Some(chrono::Utc::now().date_naive().to_string())),
        end_date: f.end_date,
        signed_at: f.signed_at,
        signed_by_name: f.signed_by_name,
        notes: f.notes,
    })
}

pub fn normalize(f: &mut DealFields) -> Result<(), SalesError> {
    let invalid = |s: &str| SalesError::Invalid(s.into());
    let value = if f.value.trim().is_empty() {
        0
    } else {
        from_string(f.value.trim()).ok_or_else(|| invalid("value must be a decimal amount"))?
    };
    if let Some(products) = &mut f.products {
        if products.items.len() > 100 {
            return Err(invalid("a deal can contain at most 100 products"));
        }
        for item in &mut products.items {
            item.name = item.name.trim().to_owned();
            if item.name.is_empty() || item.name.chars().count() > 255 || item.quantity < 1 {
                return Err(invalid("each product needs a name and a positive quantity"));
            }
        }
    }
    f.title = trim(&f.title, 255);
    f.contact_name = trim(&f.contact_name, 255);
    f.company_name = trim(&f.company_name, 255);
    f.source = trim(&f.source, 100);
    f.notes = trim(&f.notes, 10000);
    if f.title.is_empty() {
        f.title = f.company_name.clone()
    }
    if f.title.is_empty() {
        f.title = f.contact_name.clone()
    }
    if f.title.is_empty() {
        return Err(invalid("a deal needs a title"));
    }
    if f.billing.is_empty() {
        f.billing = "one_time".into()
    }
    if !matches!(f.billing.as_str(), "monthly" | "yearly" | "one_time") {
        return Err(invalid("billing must be one_time, monthly or yearly"));
    }
    if value < 0 {
        return Err(invalid("value cannot be negative"));
    }
    f.value = format_cents(value);
    if !f.expected_close_date.is_empty() && date(&f.expected_close_date).is_none() {
        return Err(invalid("expected close date must be YYYY-MM-DD"));
    }
    f.assigned_to = f.assigned_to.filter(|v| *v > 0);
    f.stage_id = f.stage_id.filter(|v| *v > 0);
    f.pipeline_id = f.pipeline_id.filter(|v| *v > 0);
    Ok(())
}
