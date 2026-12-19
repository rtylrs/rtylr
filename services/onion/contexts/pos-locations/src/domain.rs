use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocationError {
    NotFound,
    LimitExceeded,
    Validation(String),
    Other(String),
}

impl From<String> for LocationError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

impl std::fmt::Display for LocationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "location not found"),
            Self::LimitExceeded => write!(formatter, "subscription location limit exceeded"),
            Self::Validation(message) | Self::Other(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for LocationError {}

#[derive(Debug, Clone, Default)]
pub struct Location {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub address: String,
    pub phone: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct LocationInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub address: String,
    pub phone: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LocationUpdateInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub address: String,
    pub phone: String,
    pub is_active: Option<bool>,
}

pub fn validate_location_input(input: &LocationInput) -> Result<(), String> {
    if input.owner_id == 0 {
        return Err("owner id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("location name is required".to_string());
    }
    Ok(())
}

pub fn validate_location_update_input(input: &LocationUpdateInput) -> Result<(), String> {
    if input.id == 0 {
        return Err("location id is required".to_string());
    }
    if input.owner_id == 0 {
        return Err("owner id is required".to_string());
    }
    if input.name.is_empty() {
        return Err("location name is required".to_string());
    }
    Ok(())
}
