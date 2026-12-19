use chrono::NaiveDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArticleError {
    NotFound,
    Other(String),
}

impl From<String> for ArticleError {
    fn from(value: String) -> Self {
        Self::Other(value)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Article {
    pub id: i64,
    pub business_id: i64,
    pub title: String,
    pub slug: String,
    pub body: String,
    pub category: String,
    pub is_published: bool,
    pub views: i32,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ArticleInput {
    pub business_id: i64,
    pub title: String,
    pub slug: String,
    pub body: String,
    pub category: String,
    pub is_published: bool,
}
