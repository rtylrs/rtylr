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
