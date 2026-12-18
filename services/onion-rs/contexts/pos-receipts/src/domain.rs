use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptError {
    NotFound,
    Other(String),
}

impl std::fmt::Display for ReceiptError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => formatter.write_str("receipt not found"),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for ReceiptError {}

impl From<String> for ReceiptError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Receipt {
    pub id: i64,
    pub order_number: String,
    pub customer_name: String,
    pub total: f64,
    pub payment_method: String,
    pub paid_at: Option<NaiveDateTime>,
    pub business_id: i64,
}

pub fn zero_datetime() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

impl Receipt {
    pub fn paid_at_or_zero(&self) -> NaiveDateTime {
        self.paid_at.unwrap_or_else(zero_datetime)
    }

    /// Compact header line for receipt printing.
    pub fn format_receipt_header(&self) -> String {
        format!(
            "Order: {} | {} UTC",
            self.order_number,
            self.paid_at_or_zero().format("%d %b %y %H:%M")
        )
    }

    /// Total as a currency-formatted string.
    pub fn format_total(&self) -> String {
        format!("{:.2}", self.total)
    }

    /// Whether the receipt was issued on the given date (UTC).
    pub fn is_today(&self, now: DateTime<Utc>) -> bool {
        self.paid_at_or_zero().date() == now.date_naive()
    }
}
