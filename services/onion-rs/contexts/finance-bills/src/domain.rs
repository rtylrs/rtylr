use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BillError {
    NotFound,
    ReferenceNotFound,
    InvalidStatusTransition,
    PaidBillImmutable,
    Other(String),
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
    pub supplier_id: i64,
    pub supplier_name: String,
    pub purchase_order_id: Option<i64>,
    pub amount_cents: i64,
    pub currency: String,
    pub due_date: String,
    pub status: String,
    pub description: String,
}

pub fn parse_date_strict(value: &str) -> Option<NaiveDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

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
