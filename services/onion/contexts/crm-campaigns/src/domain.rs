use chrono::NaiveDateTime;

pub const STATUS_DRAFT: &str = "draft";
pub const STATUS_SCHEDULED: &str = "scheduled";
pub const STATUS_SENT: &str = "sent";
pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_PAUSED: &str = "paused";
pub const STATUS_COMPLETED: &str = "completed";
pub const STATUS_CANCELLED: &str = "cancelled";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CampaignError {
    NotFound,
    InvalidStatus,
    EmptyName,
    EmptyType,
    InvalidId,
    InvalidOwner,
    Other(String),
}

impl From<String> for CampaignError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Campaign {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub campaign_type: String,
    pub status: String,
    pub audience_segment_id: Option<i64>,
    pub subject: String,
    pub body: String,
    pub audience_count: i64,
    pub sent_count: i64,
    pub delivered_count: i64,
    pub open_count: i64,
    pub clicked_count: i64,
    pub scheduled_at: Option<NaiveDateTime>,
    pub sent_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CampaignPage {
    pub campaigns: Vec<Campaign>,
    pub total: i64,
    pub limit: i32,
    pub offset: i32,
}

#[derive(Debug, Clone, Default)]
pub struct CampaignInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub campaign_type: String,
    pub audience_segment_id: Option<i64>,
    pub subject: String,
    pub body: String,
    pub scheduled_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct CampaignUpdateInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub campaign_type: String,
    pub audience_segment_id: Option<i64>,
    pub subject: String,
    pub body: String,
    pub scheduled_at: Option<NaiveDateTime>,
}

pub fn validate_campaign_status(status: &str) -> Result<(), CampaignError> {
    match status {
        STATUS_DRAFT | STATUS_SCHEDULED | STATUS_SENT | STATUS_ACTIVE | STATUS_PAUSED
        | STATUS_COMPLETED | STATUS_CANCELLED => Ok(()),
        _ => Err(CampaignError::InvalidStatus),
    }
}

pub fn validate_campaign_input(input: &CampaignInput) -> Result<(), CampaignError> {
    if input.name.trim().is_empty() {
        return Err(CampaignError::EmptyName);
    }
    if input.campaign_type.trim().is_empty() {
        return Err(CampaignError::EmptyType);
    }
    Ok(())
}

pub fn validate_campaign_update_input(input: &CampaignUpdateInput) -> Result<(), CampaignError> {
    if input.id <= 0 {
        return Err(CampaignError::InvalidId);
    }
    if input.owner_id <= 0 {
        return Err(CampaignError::InvalidOwner);
    }
    if input.name.trim().is_empty() {
        return Err(CampaignError::EmptyName);
    }
    Ok(())
}
pub mod delivery;
