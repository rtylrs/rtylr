use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BillError {
    NotFound,
    ReferenceNotFound,
    InvalidStatusTransition,
    PaidBillImmutable,
    FuturePaymentDate,
    Other(String),
}

pub(crate) fn validate_payment_date(
    paid_on: NaiveDate,
    timezone: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(), BillError> {
    // Use the same business day and UTC fallback as Finance expense postings.
    let zone = timezone
        .trim()
        .parse::<chrono_tz::Tz>()
        .unwrap_or(chrono_tz::UTC);
    if paid_on > now.with_timezone(&zone).date_naive() {
        return Err(BillError::FuturePaymentDate);
    }
    Ok(())
}

impl From<String> for BillError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone)]
pub struct Bill {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub purchase_order_id: Option<i64>,
    pub amount_cents: i64,
    pub currency: String,
    pub due_date: NaiveDate,
    pub status: String,
    pub description: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Bill {
    pub fn is_paid(&self) -> bool {
        self.status == "paid"
    }

    pub fn is_overdue(&self, now: NaiveDateTime) -> bool {
        if self.is_paid() {
            return false;
        }
        now > self.due_date.and_hms_opt(0, 0, 0).unwrap_or_default()
    }

    pub fn days_until_due(&self, now: NaiveDateTime) -> i64 {
        let due = self.due_date.and_hms_opt(0, 0, 0).unwrap_or_default();
        (due - now).num_days()
    }
}

#[derive(Debug, Clone, Default)]
pub struct BillInput {
    pub payment: Option<(String, NaiveDate)>,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub purchase_order_id: Option<i64>,
    pub amount_cents: i64,
    pub currency: String,
    pub due_date: String,
    pub status: String,
    pub description: String,
}

pub use onion_platform::dates::parse_date_strict;

pub fn from_float64(value: f64) -> Option<i64> {
    if !value.is_finite() {
        return None;
    }
    let text = format!("{value}");
    onion_platform::money::from_string(&text)
}

pub fn validate_bill_status_transition(current: &str, next: &str) -> Result<(), BillError> {
    if current == next {
        return Ok(());
    }
    if current == "pending" && (next == "overdue" || next == "paid") {
        return Ok(());
    }
    if current == "overdue" && next == "paid" {
        return Ok(());
    }
    Err(BillError::InvalidStatusTransition)
}

pub fn validate_bill_input(input: &BillInput) -> Result<(), String> {
    if input.amount_cents <= 0 {
        return Err("amount must be positive".to_string());
    }
    if input.due_date.trim().is_empty() {
        return Err("due_date is required".to_string());
    }
    if parse_date_strict(&input.due_date).is_none() {
        return Err("due_date must be in YYYY-MM-DD format".to_string());
    }
    if !input.status.is_empty() && !matches!(input.status.as_str(), "pending" | "paid" | "overdue")
    {
        return Err(format!(
            "invalid status {:?}: must be one of pending, paid, overdue",
            input.status
        ));
    }
    Ok(())
}

pub fn validate_bill_create_input(input: &BillInput) -> Result<(), String> {
    if !input.status.is_empty() && input.status != "pending" {
        return Err("new bills must start with pending status".to_string());
    }
    validate_bill_input(input)
}
