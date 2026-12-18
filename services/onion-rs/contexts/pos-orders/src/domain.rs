pub struct Snapshot {
    pub id: i64,
    pub location: i64,
    pub number: String,
    pub status: String,
    pub payment_status: String,
    pub item_statuses: Vec<String>,
    pub menu_items: Vec<i64>,
}

pub enum OrderError {
    Missing,
    InvalidStatus,
    RequiresWorkflow,
    Internal,
}

pub fn direct_status(status: &str) -> Result<(), OrderError> {
    match status {
        "pending" | "confirmed" | "preparing" | "ready" | "served" | "cancelled" | "held" => Ok(()),
        "paid" | "refunded" | "voided" => Err(OrderError::RequiresWorkflow),
        _ => Err(OrderError::InvalidStatus),
    }
}
pub use voxie_contracts::contracts::pos::orders::v1::types::{
    ListOrdersRequest, ListOrdersResponse, Order, OrderItem,
};

pub fn receipt_suffix(raw: &str) -> Option<String> {
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    if digits.len() > 9 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    (!digits.is_empty()).then(|| format!("{digits:0>4}"))
}
