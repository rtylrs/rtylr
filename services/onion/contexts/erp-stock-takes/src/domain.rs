use chrono::NaiveDateTime;

pub const STOCK_TAKE_STATUS_DRAFT: &str = "draft";
pub const STOCK_TAKE_STATUS_IN_PROGRESS: &str = "in_progress";
pub const STOCK_TAKE_STATUS_COMPLETED: &str = "completed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockTakeError {
    NotFound,
    ReferenceNotFound,
    Incomplete,
    AlreadyCompleted,
    InsufficientStock,
    Other(String),
}

impl From<String> for StockTakeError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for StockTakeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "stock take not found"),
            Self::ReferenceNotFound => {
                write!(formatter, "stock take reference not found in business")
            }
            Self::Incomplete => {
                write!(formatter, "every stock-take item requires a physical count")
            }
            Self::AlreadyCompleted => {
                write!(
                    formatter,
                    "stock take is already completed and cannot be modified"
                )
            }
            Self::InsufficientStock => write!(formatter, "insufficient stock at location"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for StockTakeError {}

#[derive(Debug, Clone, Default)]
pub struct StockTake {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub warehouse_id: i64,
    pub status: String,
    pub notes: String,
    pub items: Vec<StockTakeItem>,
    pub started_at: Option<NaiveDateTime>,
    pub completed_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTakeItem {
    pub id: i64,
    pub stock_take_id: i64,
    pub product_id: i64,
    pub expected_qty: f64,
    pub counted_qty: f64,
    pub variance: f64,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTakeInput {
    pub warehouse_id: i64,
    pub notes: String,
    pub items: Vec<StockTakeItemInput>,
}

#[derive(Debug, Clone, Default)]
pub struct StockTakeItemInput {
    pub product_id: i64,
    pub expected_qty: f64,
    pub counted_qty: f64,
}

#[derive(Debug, Clone, Default)]
pub struct StockTakeUpdateInput {
    pub id: i64,
    pub status: String,
    pub notes: String,
    pub items: Vec<StockTakeItemInput>,
}
