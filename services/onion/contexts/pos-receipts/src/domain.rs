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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaymentStatus {
    #[default]
    Unpaid,
    Partial,
    Paid,
    Refunded,
}

impl PaymentStatus {
    /// Reads the stored status. An order with no status counts as paid only
    /// when a payment date is recorded.
    pub fn from_stored(value: Option<&str>, paid_at_recorded: bool) -> Self {
        match value {
            Some("partial") => Self::Partial,
            Some("paid") => Self::Paid,
            Some("refunded") => Self::Refunded,
            Some(_) => Self::Unpaid,
            None if paid_at_recorded => Self::Paid,
            None => Self::Unpaid,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unpaid => "unpaid",
            Self::Partial => "partial",
            Self::Paid => "paid",
            Self::Refunded => "refunded",
        }
    }
}

pub const PAYMENT_METHOD_CASH: &str = "cash";
pub const PAYMENT_METHOD_ON_ACCOUNT: &str = "on_account";

#[derive(Debug, Clone, Default)]
pub struct Receipt {
    pub id: i64,
    pub order_number: String,
    pub customer_name: String,
    pub total: f64,
    /// "cash" by default, also on an order nobody has paid.
    pub payment_method: String,
    pub payment_status: PaymentStatus,
    /// Includes `change_due`. It is 0 on an order paid online or put on account.
    pub amount_paid: f64,
    pub change_due: f64,
    /// The date of the order when `paid_at_recorded` is false.
    pub paid_at: Option<NaiveDateTime>,
    pub paid_at_recorded: bool,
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

    /// What the customer has paid, without the change handed back.
    pub fn amount_kept(&self) -> f64 {
        (self.amount_paid - self.change_due).max(0.0)
    }

    /// What is left to pay on a partly paid order.
    pub fn balance_due(&self) -> f64 {
        (self.total - self.amount_kept()).max(0.0)
    }

    /// The sentence of the receipt email that says what has been paid.
    pub fn payment_line(&self) -> String {
        const NOT_PAID: &str = "This order is not paid yet.";
        match self.payment_status {
            PaymentStatus::Paid => {}
            PaymentStatus::Refunded => return "This order was refunded.".to_string(),
            PaymentStatus::Partial if self.amount_kept() == 0.0 => return NOT_PAID.to_string(),
            PaymentStatus::Partial => {
                return format!(
                    "This order is partly paid. Paid so far: {:.2}. Left to pay: {:.2}.",
                    self.amount_kept(),
                    self.balance_due()
                )
            }
            PaymentStatus::Unpaid => return NOT_PAID.to_string(),
        }
        let on_account = self.payment_method == PAYMENT_METHOD_ON_ACCOUNT;
        let mut line = if on_account {
            "Put on your account".to_string()
        } else {
            "Paid".to_string()
        };
        if self.paid_at_recorded {
            line.push_str(&format!(
                " on {}",
                self.paid_at_or_zero().format("%Y-%m-%d %H:%M")
            ));
        }
        // An order paid online keeps the default cash method with no amount recorded.
        let cash_not_taken = self.payment_method == PAYMENT_METHOD_CASH && self.amount_paid == 0.0;
        if !on_account && !cash_not_taken {
            line.push_str(&format!(" via {}", self.payment_method));
        }
        line.push('.');
        line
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
