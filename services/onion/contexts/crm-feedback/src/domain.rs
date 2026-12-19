use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct Feedback {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub customer_id: i64,
    pub customer_name: String,
    pub feedback_type: String,
    pub score: i32,
    pub comment: String,
    pub source: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct FeedbackInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub customer_id: i64,
    pub feedback_type: String,
    pub score: i32,
    pub comment: String,
    pub source: String,
}

#[derive(Debug, Clone, Default)]
pub struct ListFilters {
    pub feedback_type: String,
    pub source: String,
    pub min_score: i32,
    pub max_score: i32,
    pub min_score_set: bool,
    pub max_score_set: bool,
}
