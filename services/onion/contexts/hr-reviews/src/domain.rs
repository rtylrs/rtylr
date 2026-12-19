use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewError {
    StaffNotFound,
    Other(String),
}

impl From<String> for ReviewError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Review {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub reviewer_id: i64,
    pub period: String,
    pub rating: f64,
    pub goals_rating: f64,
    pub values_rating: f64,
    pub skills_rating: f64,
    pub notes: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ReviewInput {
    pub staff_id: i64,
    pub reviewer_id: i64,
    pub period: String,
    pub rating: f64,
    pub goals_rating: f64,
    pub values_rating: f64,
    pub skills_rating: f64,
    pub notes: String,
    pub status: String,
}

pub fn normalize_status(status: &str) -> Result<String, ()> {
    match status.trim().to_lowercase().as_str() {
        "" => Ok("draft".to_string()),
        value @ ("draft" | "submitted" | "acknowledged") => Ok(value.to_string()),
        _ => Err(()),
    }
}

pub fn validate_ratings(ratings: [f64; 4]) -> bool {
    ratings
        .iter()
        .all(|value| !value.is_nan() && (0.0..=5.0).contains(value))
}
