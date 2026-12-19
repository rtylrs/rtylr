use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct TrainingCourse {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub duration_hours: f64,
    pub is_required: bool,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TrainingCourseInput {
    pub name: String,
    pub description: String,
    pub duration_hours: f64,
    pub is_required: bool,
}
