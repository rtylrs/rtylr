use chrono::NaiveDateTime;

#[derive(Debug, Clone, Default)]
pub struct ChatSession {
    pub id: i64,
    pub user_id: i64,
    pub session_id: String,
    pub title: String,
    pub summary: String,
    pub metadata: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
    pub last_activity: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatMessage {
    pub id: i64,
    pub session_id: String,
    pub user_id: i64,
    pub role: String,
    pub content: String,
    pub tokens_used: i32,
    pub metadata: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub context: String,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct UserMemory {
    pub id: i64,
    pub user_id: i64,
    pub memory_type: String,
    pub key: String,
    pub value: String,
    pub confidence: f64,
    pub source_session: String,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub enum MemoryError {
    ChatNotFound,
    MemoryNotFound,
    InvalidMemory,
    InvalidInput(String),
    Other(String),
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ChatNotFound => formatter.write_str("chat session not found"),
            Self::MemoryNotFound => formatter.write_str("memory not found"),
            Self::InvalidMemory => formatter.write_str("memory must be 1 to 500 characters"),
            Self::InvalidInput(message) => formatter.write_str(message),
            Self::Other(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for MemoryError {}

impl From<String> for MemoryError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}
