use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentError {
    NotFound,
    StaffNotFound,
    Other(String),
}

impl From<String> for DocumentError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Document {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub staff_id: i64,
    pub name: String,
    pub document_type: String,
    pub file_url: String,
    pub expiry_date: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct DocumentInput {
    pub staff_id: i64,
    pub name: String,
    pub document_type: String,
    pub file_url: String,
    pub expiry_date: String,
}
