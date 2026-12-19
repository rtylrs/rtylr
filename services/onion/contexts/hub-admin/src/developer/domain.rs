use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct ApiKeyRecord {
    pub id: i64,
    pub name: String,
    pub key_prefix: String,
    pub scopes: Vec<String>,
    pub created_at: Option<NaiveDateTime>,
    pub last_used_at: Option<NaiveDateTime>,
    pub expires_at: Option<NaiveDateTime>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct WebhookRecord {
    pub id: i64,
    pub url: String,
    pub events: Vec<String>,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub last_triggered_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct WebhookDeliveryRecord {
    pub id: i64,
    pub webhook_id: i64,
    pub event_id: i64,
    pub event_type: String,
    pub status: String,
    pub attempts: i32,
    pub max_attempts: i32,
    pub response_status: i32,
    pub last_error: String,
    pub next_attempt_at: Option<NaiveDateTime>,
    pub delivered_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub enum DeveloperError {
    InvalidApiKey(String),
    ApiKeyNotFound,
    InvalidWebhook(String),
    WebhookNotFound,
    Other(String),
}

impl DeveloperError {
    pub fn detail(&self) -> String {
        match self {
            Self::InvalidApiKey(detail) | Self::InvalidWebhook(detail) => detail.clone(),
            Self::ApiKeyNotFound => "api key not found".into(),
            Self::WebhookNotFound => "webhook not found".into(),
            Self::Other(message) => message.clone(),
        }
    }
}

impl std::fmt::Display for DeveloperError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.detail())
    }
}

impl std::error::Error for DeveloperError {}
