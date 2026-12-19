use chrono::{Duration, NaiveDateTime, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalError {
    TerminalNotFound,
    LocationNotFound,
    Validation(String),
    Other(String),
}

impl From<String> for TerminalError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for TerminalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TerminalNotFound => write!(formatter, "terminal not found"),
            Self::LocationNotFound => write!(formatter, "location not found"),
            Self::Validation(message) | Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for TerminalError {}

#[derive(Debug, Clone, Default)]
pub struct Terminal {
    pub id: i64,
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
    pub is_active: bool,
    pub last_seen_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
}

impl Terminal {
    pub fn is_online(&self) -> bool {
        let Some(last_seen_at) = self.last_seen_at else {
            return false;
        };
        Utc::now().naive_utc().signed_duration_since(last_seen_at) <= Duration::minutes(5)
    }
}

#[derive(Debug, Clone, Default)]
pub struct TerminalInput {
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TerminalUpdateInput {
    pub id: i64,
    pub business_id: i64,
    pub branch_id: i64,
    pub name: String,
    pub device_id: Option<String>,
    pub is_active: bool,
}

pub fn validate_terminal_input(input: &TerminalInput) -> Result<(), String> {
    if input.business_id == 0 {
        return Err("business id is required".to_string());
    }
    if input.branch_id == 0 {
        return Err("branch id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("terminal name is required".to_string());
    }
    Ok(())
}

pub fn validate_terminal_update_input(input: &TerminalUpdateInput) -> Result<(), String> {
    if input.id == 0 {
        return Err("terminal id is required".to_string());
    }
    if input.business_id == 0 {
        return Err("business id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("terminal name is required".to_string());
    }
    Ok(())
}
