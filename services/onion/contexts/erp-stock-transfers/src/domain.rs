use chrono::NaiveDateTime;

pub const STOCK_TRANSFER_NOT_FOUND: &str = "stock transfer not found";
pub const STOCK_TRANSFER_REFERENCE_NOT_FOUND: &str =
    "stock transfer reference not found in business";
pub const STOCK_TRANSFER_INVALID: &str = "invalid stock transfer";
pub const STOCK_TRANSFER_INVALID_TRANSITION: &str = "invalid stock transfer status transition";
pub const INSUFFICIENT_STOCK: &str = "insufficient stock at location";

pub const STOCK_TRANSFER_STATUS_DRAFT: &str = "draft";
pub const STOCK_TRANSFER_STATUS_IN_TRANSIT: &str = "in_transit";
pub const STOCK_TRANSFER_STATUS_RECEIVED: &str = "received";
pub const STOCK_TRANSFER_STATUS_CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, Default)]
pub struct StockTransfer {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub from_warehouse_id: i64,
    pub to_warehouse_id: i64,
    pub status: String,
    pub notes: String,
    pub items: Vec<StockTransferItem>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTransferItem {
    pub id: i64,
    pub transfer_id: i64,
    pub product_id: i64,
    pub quantity: f64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTransferInput {
    pub from_warehouse_id: i64,
    pub to_warehouse_id: i64,
    pub notes: String,
    pub items: Vec<StockTransferItemInput>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTransferItemInput {
    pub product_id: i64,
    pub quantity: f64,
}

pub fn validate_stock_transfer_input(input: &StockTransferInput) -> Result<(), String> {
    if input.from_warehouse_id <= 0 {
        return Err("from_warehouse_id must be positive".to_string());
    }
    if input.to_warehouse_id <= 0 {
        return Err("to_warehouse_id must be positive".to_string());
    }
    if input.from_warehouse_id == input.to_warehouse_id {
        return Err("from_warehouse_id and to_warehouse_id must be different".to_string());
    }
    if input.items.is_empty() {
        return Err("at least one transfer item is required".to_string());
    }
    for (index, item) in input.items.iter().enumerate() {
        if item.product_id <= 0 {
            return Err(format!("item[{index}]: product_id must be positive"));
        }
        if item.quantity <= 0.0 || !item.quantity.is_finite() {
            return Err(format!(
                "item[{index}]: quantity must be a finite value greater than zero"
            ));
        }
    }
    Ok(())
}

pub fn invalid_stock_transfer_error(detail: &str) -> String {
    format!("{STOCK_TRANSFER_INVALID}: {detail}")
}

pub fn is_invalid_stock_transfer_error(error: &str) -> bool {
    error == STOCK_TRANSFER_INVALID || error.starts_with("invalid stock transfer: ")
}

pub fn validate_stock_transfer_status_transition(current: &str, next: &str) -> Result<(), String> {
    if current == next {
        return Ok(());
    }
    if current == STOCK_TRANSFER_STATUS_RECEIVED || current == STOCK_TRANSFER_STATUS_CANCELLED {
        return Err(STOCK_TRANSFER_INVALID_TRANSITION.to_string());
    }
    match current {
        STOCK_TRANSFER_STATUS_DRAFT
            if next == STOCK_TRANSFER_STATUS_IN_TRANSIT
                || next == STOCK_TRANSFER_STATUS_RECEIVED
                || next == STOCK_TRANSFER_STATUS_CANCELLED =>
        {
            Ok(())
        }
        STOCK_TRANSFER_STATUS_IN_TRANSIT
            if next == STOCK_TRANSFER_STATUS_RECEIVED
                || next == STOCK_TRANSFER_STATUS_CANCELLED =>
        {
            Ok(())
        }
        _ => Err(STOCK_TRANSFER_INVALID_TRANSITION.to_string()),
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum StockAction {
    Receive,
    Adjust,
    Waste,
    Transfer(i64),
}
pub struct StockChange {
    pub action: StockAction,
    pub branch: i64,
    pub product: i64,
    pub quantity: f64,
    pub note: String,
    pub employee: i64,
}
/// A till entry that takes stock out without a sale, such as waste. Its
/// `client_key` makes a retried or replayed entry move stock once.
pub struct StockUse {
    pub client_key: String,
    pub kind: &'static str,
    pub reason: Option<String>,
    pub note: Option<String>,
    /// When it happened, in UTC. None is now.
    pub occurred_at: Option<chrono::NaiveDateTime>,
    /// Who had the staff meal.
    pub related_user: Option<i64>,
    /// The order it was used for.
    pub order: Option<i64>,
    /// Recorded at the Register, where it has already happened: the stock may go below zero, and
    /// a product turned off since is accepted.
    pub register: bool,
    /// The PIN employee's roster entry.
    pub roster: Option<i64>,
    /// False when the PIN employee was no longer active staff of the location.
    pub actor_verified: bool,
    /// The account the till is signed in with.
    pub recorded_by: i64,
}
#[derive(Debug, PartialEq)]
pub struct StockUseRecorded {
    pub movement_id: i64,
    /// True when `client_key` had already been recorded and nothing moved.
    pub duplicate: bool,
}
