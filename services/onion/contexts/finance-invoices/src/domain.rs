#[derive(Debug)]
pub enum PaymentError {
    Missing,
    Closed,
    Excess,
    Nothing,
    Storage,
}
impl From<sqlx::Error> for PaymentError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub fn method(raw: &str) -> Option<&'static str> {
    Some(
        match raw.trim().to_lowercase().replace(['-', ' '], "_").as_str() {
            "" | "cash" => "cash",
            "card" | "credit_card" | "debit_card" => "card",
            "bank_transfer" | "transfer" | "bank" | "ach" | "wire" | "wire_transfer" => {
                "bank_transfer"
            }
            "cheque" | "check" => "cheque",
            "online" | "paypal" | "stripe" => "online",
            "other" => "other",
            _ => return None,
        },
    )
}
pub mod draft;
pub struct Candidate {
    pub id: i64,
    pub business: i64,
    pub number: String,
    pub client: String,
    pub currency: String,
    pub amount: f64,
    pub due: chrono::NaiveDate,
    pub creator: Option<i64>,
    pub previous: i8,
}
impl Candidate {
    pub fn stage(&self, today: chrono::NaiveDate) -> Option<i8> {
        let stage = match (today - self.due).num_days() {
            1..=3 => 1,
            7..=9 => 2,
            30..=32 => 3,
            _ => return None,
        };
        (stage > self.previous).then_some(stage)
    }
}
pub fn validate_status(status: &str) -> Result<(), &'static str> {
    match status {
        "paid" | "partial" => Err("Invoice status is set by recording a payment"),
        "draft" | "sent" | "viewed" | "overdue" | "cancelled" | "void" => Ok(()),
        _ => Err("Invalid invoice status"),
    }
}
pub fn transition(from: &str, to: &str) -> bool {
    match from {
        "draft" => matches!(to, "draft" | "sent" | "cancelled" | "void"),
        "sent" | "viewed" | "overdue" => {
            matches!(to, "sent" | "viewed" | "overdue" | "cancelled" | "void")
        }
        _ => false,
    }
}
/// Why an invoice keeps its status.
#[derive(Debug)]
pub enum StatusError {
    Missing,
    HasPayment,
    Closed,
    Storage,
}
impl From<sqlx::Error> for StatusError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub fn change_status(from: &str, has_payment: bool, to: &str) -> Result<(), StatusError> {
    let voids = |status| matches!(status, "cancelled" | "void");
    if voids(to) && !voids(from) && has_payment {
        return Err(StatusError::HasPayment);
    }
    transition(from, to)
        .then_some(())
        .ok_or(StatusError::Closed)
}
#[derive(Debug)]
pub enum ProjectError {
    Missing,
    Invoice,
    Locked,
    Invalid,
    Storage,
}
impl From<sqlx::Error> for ProjectError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
pub fn editable_project(status: &str) -> Result<(), ProjectError> {
    match status {
        "cancelled" | "void" => Err(ProjectError::Locked),
        "draft" | "sent" | "viewed" | "partial" | "paid" | "overdue" => Ok(()),
        _ => Err(ProjectError::Invalid),
    }
}
pub struct Page {
    pub number: i64,
    pub size: i64,
    pub limit: i64,
    pub offset: i64,
}
impl Page {
    pub fn new(number: i64, size: i64) -> Self {
        let number = number.max(1);
        let size = if size < 1 { 50 } else { size };
        let limit = size.min(500);
        Self {
            number,
            size,
            limit,
            offset: (number - 1).saturating_mul(limit).min(10000),
        }
    }
    pub fn trim<T>(&self, rows: &mut Vec<T>) -> bool {
        let more = rows.len() > self.limit as usize;
        rows.truncate(self.limit as usize);
        more
    }
}
