use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteError {
    NotFound,
    NotEditable,
    AlreadyConverted,
    TotalMismatch,
    Other(String),
}

impl From<String> for QuoteError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone)]
pub struct Quote {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub items: String,
    pub subtotal: f64,
    pub tax: f64,
    pub discount: f64,
    pub total: f64,
    pub valid_until: Option<NaiveDate>,
    pub notes: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Quote {
    pub fn is_editable(&self) -> bool {
        self.status == "draft" || self.status == "sent"
    }

    pub fn is_expired(&self, now: NaiveDateTime) -> bool {
        if self.status == "accepted" || self.status == "declined" {
            return false;
        }
        let Some(valid_until) = self.valid_until else {
            return false;
        };
        let deadline = valid_until.and_hms_opt(0, 0, 0).unwrap_or_default();
        now > deadline
    }

    pub fn net_total(&self) -> f64 {
        self.subtotal - self.discount + self.tax
    }
}

#[derive(Debug, Clone, Default)]
pub struct QuoteInput {
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub items: String,
    pub subtotal: f64,
    pub tax: f64,
    pub discount: f64,
    pub total: f64,
    pub valid_until: String,
    pub notes: String,
}

pub const VALID_QUOTE_STATUSES: &[&str] = &[
    "draft",
    "sent",
    "accepted",
    "declined",
    "rejected",
    "expired",
    "converted",
];

pub fn is_valid_quote_status(status: &str) -> bool {
    VALID_QUOTE_STATUSES.contains(&status)
}

pub fn normalize_quote_status(status: &str) -> String {
    if status == "declined" {
        "rejected".to_string()
    } else {
        status.to_string()
    }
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

pub fn validate_quote_input(input: &QuoteInput) -> Result<(), String> {
    if input.customer_name.trim().is_empty() {
        return Err("customer_name is required".to_string());
    }
    if input.total < 0.0 {
        return Err("total must not be negative".to_string());
    }
    if input.subtotal < 0.0 {
        return Err("subtotal must not be negative".to_string());
    }
    if input.tax < 0.0 {
        return Err("tax must not be negative".to_string());
    }
    if input.discount < 0.0 {
        return Err("discount must not be negative".to_string());
    }
    if (input.total - (input.subtotal - input.discount + input.tax)).abs() > 0.005 {
        return Err("total must equal subtotal - discount + tax".to_string());
    }
    if !input.status.is_empty() && !is_valid_quote_status(&input.status) {
        return Err(format!("invalid status {:?}", input.status));
    }
    if !input.valid_until.is_empty() && parse_date_strict(&input.valid_until).is_none() {
        return Err("valid_until must be in YYYY-MM-DD format".to_string());
    }
    Ok(())
}
