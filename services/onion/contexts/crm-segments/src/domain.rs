use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SegmentError {
    NotFound,
    Other(String),
}

impl From<String> for SegmentError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Segment {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub filters: Vec<u8>,
    pub customer_count: i64,
    pub last_calculated_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SegmentInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub filters: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct SegmentUpdateInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub description: String,
    pub filters: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct SegmentCustomer {
    pub consent: std::collections::HashMap<String, bool>,
    pub id: i64,
    pub owner_id: i64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub date_of_birth: Option<String>,
    pub gender: String,
    pub address: String,
    pub city: String,
    pub country: String,
    pub loyalty_points: i64,
    pub total_spent: f64,
    pub visit_count: i64,
    pub last_visit_at: Option<NaiveDateTime>,
    pub loyalty_tier: String,
    pub tags: Vec<String>,
    pub notes: String,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct SegmentDetail {
    pub segment: Segment,
    pub customers: Vec<SegmentCustomer>,
}
