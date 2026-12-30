use chrono::{NaiveDate, NaiveDateTime};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentError {
    NotFound,
    StaffNotFound,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LegacyDocumentError {
    NotFound,
    StorageModeInvalid,
    Other(String),
}

/// Whose documents a caller may read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentReader {
    Everyone,
    /// Documents of the staff and employee records linked to this user.
    Own {
        user_id: i64,
    },
}

impl DocumentReader {
    pub fn own_user_id(self) -> Option<i64> {
        match self {
            Self::Everyone => None,
            Self::Own { user_id } => Some(user_id),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LegacyDocumentRecord {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub employee_id: i64,
    pub document_type: String,
    pub title: String,
    pub storage_mode: String,
    pub file_url: String,
    pub external_url: String,
    pub expiry_date: Option<NaiveDate>,
    pub uploaded_by: i64,
    pub employee_name: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct LegacyCreateDocumentParams {
    pub employee_id: i64,
    pub document_type: String,
    pub title: String,
    pub storage_mode: String,
    pub file_url: String,
    pub external_url: String,
    pub expiry_date: Option<NaiveDate>,
    pub uploaded_by: i64,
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
