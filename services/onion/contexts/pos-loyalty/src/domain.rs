use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoyaltyError {
    ConfigNotFound,
    InsufficientPoints,
    LoyaltyNotEnabled,
    MinRedeemNotReached,
    OrderRequired,
    OrderNotPaid,
    OrderAlreadyEarned,
    Other(String),
}

impl std::fmt::Display for LoyaltyError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ConfigNotFound => write!(formatter, "loyalty config not found"),
            Self::InsufficientPoints => write!(formatter, "insufficient loyalty points"),
            Self::LoyaltyNotEnabled => write!(formatter, "loyalty program is not enabled"),
            Self::MinRedeemNotReached => write!(formatter, "minimum redeem points not reached"),
            Self::OrderRequired => write!(formatter, "a paid order is required to earn points"),
            Self::OrderNotPaid => write!(formatter, "order is not paid for this customer"),
            Self::OrderAlreadyEarned => {
                write!(formatter, "points were already earned for this order")
            }
            Self::Other(error) => write!(formatter, "{error}"),
        }
    }
}

impl From<String> for LoyaltyError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct LoyaltyConfig {
    pub id: i64,
    pub business_id: i64,
    pub is_enabled: bool,
    pub points_per_dollar: f64,
    pub redemption_rate: f64,
    pub min_redeem_points: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateLoyaltyConfigInput {
    pub business_id: i64,
    pub is_enabled: bool,
    pub points_per_dollar: f64,
    pub redemption_rate: f64,
    pub min_redeem_points: i32,
}

#[derive(Debug, Clone, Default)]
pub struct LoyaltyTransaction {
    pub id: i64,
    pub business_id: i64,
    pub customer_id: i64,
    pub order_id: Option<i64>,
    pub transaction_type: String,
    pub points: i32,
    pub balance_after: i32,
    pub note: Option<String>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct EarnPointsInput {
    pub business_id: i64,
    pub customer_id: i64,
    pub order_id: Option<i64>,
    pub points: i32,
}

#[derive(Debug, Clone, Default)]
pub struct RedeemPointsInput {
    pub business_id: i64,
    pub customer_id: i64,
    pub points: i32,
}
