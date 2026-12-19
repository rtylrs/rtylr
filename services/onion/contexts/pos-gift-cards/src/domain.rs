use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GiftCardError {
    NotFound,
    CodeExists,
    Inactive,
    Expired,
    InsufficientBalance,
    InvalidTender,
    InvalidOrder,
    Other(String),
}

impl std::fmt::Display for GiftCardError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "gift card not found"),
            Self::CodeExists => write!(formatter, "gift card code already exists"),
            Self::Inactive => write!(formatter, "gift card is inactive"),
            Self::Expired => write!(formatter, "gift card has expired"),
            Self::InsufficientBalance => write!(formatter, "insufficient gift card balance"),
            Self::InvalidTender => write!(formatter, "gift card tender reference is invalid"),
            Self::InvalidOrder => write!(formatter, "gift card order reference is invalid"),
            Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for GiftCardError {}

impl From<String> for GiftCardError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct GiftCard {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub customer_id: i64,
    pub code: String,
    pub initial_amount: f64,
    pub current_balance: f64,
    pub customer_name: String,
    pub customer_email: String,
    pub is_active: bool,
    pub expires_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct GiftCardInput {
    pub paid_order_id: i64,
    pub code: String,
    pub initial_amount: f64,
    pub customer_name: String,
    pub customer_email: String,
    pub expires_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct RedeemInput {
    pub order_id: i64,
    pub code: String,
    pub amount: f64,
}

pub fn mask_code(code: &str) -> String {
    let runes: Vec<char> = code.chars().collect();
    if runes.len() <= 4 {
        return "****".to_string();
    }
    let tail: String = runes[runes.len() - 4..].iter().collect();
    format!("****{tail}")
}

pub fn validate_gift_card_input(input: &GiftCardInput) -> Result<(), GiftCardError> {
    if input.paid_order_id <= 0 {
        return Err(GiftCardError::Other("paid order id is required".into()));
    }
    if input.code.is_empty() {
        return Err(GiftCardError::Other("gift card code is required".into()));
    }
    if input.initial_amount <= 0.0 {
        return Err(GiftCardError::Other(
            "initial amount must be positive".into(),
        ));
    }
    Ok(())
}

pub fn validate_redeem_input(input: &RedeemInput) -> Result<(), GiftCardError> {
    if input.order_id <= 0 {
        return Err(GiftCardError::Other("order id is required".into()));
    }
    if input.code.is_empty() {
        return Err(GiftCardError::Other("gift card code is required".into()));
    }
    if input.amount <= 0.0 {
        return Err(GiftCardError::Other(
            "redeem amount must be positive".into(),
        ));
    }
    Ok(())
}
