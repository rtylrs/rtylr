use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrationError {
    NotFound,
    InvalidProvider,
    InvalidConfig,
    Other(String),
}

impl std::fmt::Display for IntegrationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "integration not found"),
            Self::InvalidProvider => write!(formatter, "unsupported integration provider"),
            Self::InvalidConfig => {
                write!(formatter, "integration config must be a JSON object")
            }
            Self::Other(error) => write!(formatter, "{error}"),
        }
    }
}

impl From<String> for IntegrationError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Integration {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub provider: String,
    pub status: String,
    pub config: Vec<u8>,
    pub connected_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}
