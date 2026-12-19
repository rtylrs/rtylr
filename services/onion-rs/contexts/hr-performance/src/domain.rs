use chrono::NaiveDateTime;

pub const PERMISSION_MANAGE_PERFORMANCE: &str = "hr:employees:manage";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerformanceError {
    ReviewCycleNotFound,
    ReviewNotFound,
    ReviewAlreadySubmitted,
    GoalNotFound,
    InvalidRating,
    CycleNotDraft,
    CycleAlreadyOpen,
    ReviewNotSubmitted,
    EmployeeNotFound,
    GoalSubjectNotAllowed,
    AccessDenied,
    EmptyCycleName,
    InvalidCycleType,
    EmptyGoalTitle,
    NegativeGoalWeight,
    InvalidGoalWeight,
    Other(String),
}

impl From<String> for PerformanceError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct ReviewCycleRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub cycle_type: String,
    pub period_start: String,
    pub period_end: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PerformanceReviewRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub review_cycle_id: i64,
    pub reviewer_employee_id: i64,
    pub review_type: String,
    pub overall_rating: String,
    pub narrative: String,
    pub status: String,
    pub shared_with_employee_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ReviewGoalRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub review_cycle_id: i64,
    pub title: String,
    pub description: String,
    pub weight: f64,
    pub success_criteria: String,
    pub status: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct PerformanceConfigRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub rating_scale_type: String,
    pub rating_min: i32,
    pub rating_max: i32,
    pub rating_labels: String,
    pub peer_feedback_enabled: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

pub fn default_performance_config() -> PerformanceConfigRecord {
    PerformanceConfigRecord {
        rating_scale_type: "numeric".to_string(),
        rating_min: 1,
        rating_max: 5,
        peer_feedback_enabled: false,
        ..Default::default()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CreateReviewCycleParams {
    pub name: String,
    pub cycle_type: String,
    pub period_start: String,
    pub period_end: String,
}

#[derive(Debug, Clone, Default)]
pub struct CreateGoalParams {
    pub employee_id: i64,
    pub review_cycle_id: i64,
    pub title: String,
    pub description: String,
    pub weight: f64,
    pub success_criteria: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpdateGoalParams {
    pub title: String,
    pub description: String,
    pub weight: f64,
    pub success_criteria: String,
    pub status: String,
}

#[derive(Debug, Clone, Default)]
pub struct UpsertConfigParams {
    pub rating_scale_type: String,
    pub rating_min: i32,
    pub rating_max: i32,
    pub rating_labels: String,
    pub peer_feedback_enabled: bool,
}

pub fn is_valid_cycle_type(cycle_type: &str) -> bool {
    matches!(
        cycle_type,
        "quarterly" | "annual" | "mid_year" | "custom" | "probation" | "adhoc"
    )
}

pub fn validate_review_cycle(params: &CreateReviewCycleParams) -> Result<(), PerformanceError> {
    if params.name.trim().is_empty() {
        return Err(PerformanceError::EmptyCycleName);
    }
    if !params.cycle_type.is_empty() && !is_valid_cycle_type(&params.cycle_type) {
        return Err(PerformanceError::InvalidCycleType);
    }
    Ok(())
}

pub fn validate_goal(params: &CreateGoalParams) -> Result<(), PerformanceError> {
    if params.title.trim().is_empty() {
        return Err(PerformanceError::EmptyGoalTitle);
    }
    if params.weight.is_nan() || params.weight.is_infinite() || params.weight > 100.0 {
        return Err(PerformanceError::InvalidGoalWeight);
    }
    if params.weight < 0.0 {
        return Err(PerformanceError::NegativeGoalWeight);
    }
    Ok(())
}

pub fn normalize_list_page(mut limit: i32, mut offset: i32) -> (i32, i32) {
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    (limit, offset)
}

pub fn parse_date_strict(value: &str) -> Option<chrono::NaiveDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}
