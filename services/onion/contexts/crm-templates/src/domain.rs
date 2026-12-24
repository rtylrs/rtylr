use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateError {
    NotFound,
    Other(String),
}

impl From<String> for TemplateError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Template {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub template_type: String,
    pub subject: String,
    pub body: String,
    pub variables: Vec<u8>,
    pub is_active: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct TemplateInput {
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub template_type: String,
    pub subject: String,
    pub body: String,
    pub variables: Vec<u8>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TemplateUpdateInput {
    pub id: i64,
    pub owner_id: i64,
    pub business_id: i64,
    pub name: String,
    pub template_type: String,
    pub subject: String,
    pub body: String,
    pub variables: Vec<u8>,
    pub is_active: bool,
}
