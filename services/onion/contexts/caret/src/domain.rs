pub mod registry_data;
pub mod tools;

use chrono::NaiveDateTime;

pub use tools::{
    active_replies, ai_provider_status, enrich_tool_definition, normalize_tool_input, parse_mode,
    pending_tool_approvals, tool_allowed_for_mode, tool_by_name, tool_proposal, tools_for_mode,
    validate_tool_invocation, CaretMode, ToolDef, ToolProposal,
};

#[derive(Debug, Clone, Default)]
pub struct BuddySettings {
    pub business_id: i64,
    pub run_as_user_id: i64,
    pub enabled: bool,
    pub instructions: String,
    pub interval_minutes: i64,
    pub daily_run_cap: i64,
}

#[derive(Debug, Clone, Default)]
pub struct BuddyRun {
    pub id: i64,
    pub trigger_kind: String,
    pub status: String,
    pub report: String,
    pub error: String,
    pub tool_calls: i32,
    pub tokens: i64,
    pub created_at: Option<NaiveDateTime>,
    pub started_at: Option<NaiveDateTime>,
    pub finished_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BuddyAction {
    pub id: i64,
    pub run_id: i64,
    pub tool_name: String,
    pub input: serde_json::Value,
    pub status: String,
    pub decided_by: i64,
    pub result: Option<serde_json::Value>,
    pub expires_at: Option<NaiveDateTime>,
    pub created_at: Option<NaiveDateTime>,
    pub decided_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct BuddyRoutine {
    pub id: i64,
    pub buddy_id: i64,
    pub business_id: i64,
    pub user_id: i64,
    pub name: String,
    pub instructions: String,
    pub every_minutes: i64,
    pub enabled: bool,
    pub next_run_at: Option<NaiveDateTime>,
    pub last_run_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct RoutineChange {
    pub name: Option<String>,
    pub instructions: Option<String>,
    pub every_minutes: Option<i64>,
    pub enabled: Option<bool>,
    pub next_run_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Default)]
pub struct ChatSession {
    pub id: i64,
    pub user_id: i64,
    pub session_id: String,
    pub title: String,
    pub summary: String,
    pub metadata: String,
}

#[derive(Debug, Clone, Default)]
pub struct ConversationMessage {
    pub id: i64,
    pub session_id: String,
    pub user_id: i64,
    pub role: String,
    pub content: String,
    pub tokens_used: i32,
    pub metadata: String,
    pub created_at: Option<NaiveDateTime>,
}

#[derive(Debug, Clone)]
pub struct ReplyFeedback {
    pub session_id: String,
    pub message_id: i64,
    pub rating: String,
    pub reason: String,
    pub prompt: String,
    pub reply: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaretError {
    PermissionDenied,
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    InvalidFeedback(String),
    Internal(String),
}

impl CaretError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }
}
