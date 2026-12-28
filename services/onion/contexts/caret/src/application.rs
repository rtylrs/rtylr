use std::sync::Arc;

use async_trait::async_trait;
use chrono::{Duration, NaiveDateTime, Utc};
use onion_platform::auth::AuthUser;
use serde_json::{Map, Value};

use crate::chat_tools::READ_TOOLS;
use crate::domain::{
    active_replies, ai_provider_status, normalize_tool_input, parse_mode, pending_tool_approvals,
    tool_allowed_for_mode, tool_by_name, tool_proposal, tools_for_mode, validate_tool_invocation,
    BuddyAction, BuddyRoutine, BuddyRun, BuddySettings, CaretError, CaretMode, ChatSession,
    ConversationMessage, ReplyFeedback, ToolDef,
};
use crate::infrastructure::ROUTINE_NOT_FOUND;

const MAX_FEEDBACK_REASON_RUNES: usize = 1000;
const FEEDBACK_EXCERPT_BYTES: usize = 2500;

#[async_trait]
pub trait CaretRepository: Send + Sync {
    async fn buddy_settings(&self, business_id: i64) -> Result<Option<BuddySettings>, String>;
    async fn save_buddy_settings(&self, settings: &BuddySettings) -> Result<(), String>;
    async fn buddy_runs(&self, business_id: i64) -> Result<Vec<BuddyRun>, String>;
    async fn buddy_actions(
        &self,
        business_id: i64,
        status: &str,
    ) -> Result<Vec<BuddyAction>, String>;
    async fn buddy_action(&self, business_id: i64, id: i64) -> Result<Option<BuddyAction>, String>;
    async fn claim_buddy_action(
        &self,
        business_id: i64,
        id: i64,
        user_id: i64,
        status: &str,
    ) -> Result<bool, String>;
    async fn finish_buddy_action(
        &self,
        business_id: i64,
        id: i64,
        user_id: i64,
        status: &str,
        result: &Value,
    ) -> Result<(), String>;
    async fn buddy_routines(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<BuddyRoutine>, String>;
    async fn create_buddy_routine(&self, routine: &BuddyRoutine) -> Result<BuddyRoutine, String>;
    async fn buddy_routine(
        &self,
        business_id: i64,
        user_id: i64,
        id: i64,
    ) -> Result<Option<BuddyRoutine>, String>;
    async fn update_buddy_routine(&self, routine: &BuddyRoutine) -> Result<(), String>;
    async fn delete_buddy_routine(
        &self,
        business_id: i64,
        user_id: i64,
        id: i64,
    ) -> Result<(), String>;
    async fn get_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Option<ChatSession>, String>;
    async fn create_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        title: &str,
        metadata: &str,
        business_id: i64,
    ) -> Result<Option<ChatSession>, String>;
    async fn latest_assistant_at(&self, session_id: &str) -> Result<Option<NaiveDateTime>, String>;
    async fn session_messages(&self, session_id: &str) -> Result<Vec<ConversationMessage>, String>;
    async fn context_messages(&self, session_id: &str) -> Result<Vec<ConversationMessage>, String>;
    async fn create_message(
        &self,
        session_id: &str,
        user_id: i64,
        role: &str,
        content: &str,
        tokens_used: i32,
    ) -> Result<i64, String>;
    /// Saves a chat message with its metadata and marks the chat as active.
    async fn save_chat_message(
        &self,
        session_id: &str,
        user_id: i64,
        role: &str,
        content: &str,
        tokens_used: i32,
        metadata: &Value,
    ) -> Result<i64, String>;
    async fn project_context(
        &self,
        project_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Option<String>, String>;
    async fn saved_memories(&self, user_id: i64, business_id: i64) -> Result<Vec<String>, String>;
    async fn save_reply_feedback(
        &self,
        user_id: i64,
        feedback: &ReplyFeedback,
    ) -> Result<(), String>;
    async fn pending_reply_feedback_count(&self, user_id: i64) -> Result<i64, String>;
    async fn enqueue_due(&self, limit: i64) -> Result<usize, String>;
}

pub const BUDDY_ENABLED_ENV: &str = "CARET_BUDDY_ENABLED";
pub const BUDDY_SCHEDULE_ENV: &str = "CARET_BUDDY_SCHEDULE";
pub const BUDDY_SCHEDULE_JOB_NAME: &str = "caret.buddy_schedule";
pub const BUDDY_DEFAULT_SCHEDULE: &str = "* * * * *";
pub const BUDDY_SCHEDULE_BATCH_LIMIT: i64 = 100;

fn buddy_enabled_value(raw: &str) -> bool {
    !matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "0" | "f" | "false" | "no" | "off"
    )
}

pub fn buddy_enabled() -> bool {
    buddy_enabled_value(&std::env::var(BUDDY_ENABLED_ENV).unwrap_or_default())
}

pub fn buddy_schedule() -> String {
    let raw = std::env::var(BUDDY_SCHEDULE_ENV).unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        BUDDY_DEFAULT_SCHEDULE.to_string()
    } else {
        trimmed.to_string()
    }
}

pub async fn enqueue_due_buddy_runs(
    pool: &sqlx::mysql::MySqlPool,
    limit: i64,
) -> Result<usize, String> {
    crate::infrastructure::enqueue_due(pool, limit).await
}

pub async fn run_buddy_schedule(pool: &sqlx::mysql::MySqlPool) -> Result<usize, String> {
    if !buddy_enabled() {
        return Ok(0);
    }
    enqueue_due_buddy_runs(pool, BUDDY_SCHEDULE_BATCH_LIMIT).await
}

pub struct ToolDecisionOutcome {
    pub tool_call_id: String,
    pub status: String,
    pub message: String,
    pub executed: bool,
    pub tool: ToolDef,
    pub preview: String,
    pub output: Option<Value>,
    pub duration_ms: i64,
    pub action: String,
}

pub struct BuddyThreadOutcome {
    pub session_id: String,
    pub last_post_at: Option<NaiveDateTime>,
}

#[derive(Clone)]
pub struct CaretService {
    repository: Arc<dyn CaretRepository>,
}

impl CaretService {
    pub fn new(repository: Arc<dyn CaretRepository>) -> Self {
        Self { repository }
    }

    pub fn list_tools(&self, mode: &str) -> Vec<ToolDef> {
        // The registry also names tools that nothing runs yet.
        tools_for_mode(parse_mode(mode))
            .into_iter()
            .filter(|tool| READ_TOOLS.iter().any(|read| read.name == tool.name))
            .collect()
    }

    pub fn provider_status(&self) -> (bool, String, Map<String, Value>) {
        ai_provider_status()
    }

    pub async fn enqueue_due_runs(&self, limit: i64) -> Result<usize, String> {
        self.repository.enqueue_due(limit).await
    }

    pub async fn run_buddy_schedule(&self) -> Result<usize, String> {
        if !buddy_enabled() {
            return Ok(0);
        }
        self.enqueue_due_runs(BUDDY_SCHEDULE_BATCH_LIMIT).await
    }

    pub async fn decide_tool(
        &self,
        auth: Option<&AuthUser>,
        tool_call_id: &str,
        name: &str,
        input: Map<String, Value>,
        decision: &str,
        mode: &str,
        session_id: &str,
    ) -> Result<ToolDecisionOutcome, CaretError> {
        if tool_call_id.trim().is_empty() {
            return Err(CaretError::bad_request("tool_call_id is required"));
        }
        if tool_call_id.trim().len() > 128 {
            return Err(CaretError::bad_request("tool_call_id is too long"));
        }
        if name.trim().is_empty() {
            return Err(CaretError::bad_request("name is required"));
        }
        let decision = decision.trim().to_lowercase();
        if decision != "approve" && decision != "deny" {
            return Err(CaretError::bad_request("decision must be approve or deny"));
        }
        let tool_name = name.trim();
        let Some(tool) = tool_by_name(tool_name) else {
            let outcome = ToolDecisionOutcome {
                tool_call_id: tool_call_id.to_string(),
                status: "error".into(),
                message: "Tool is not registered. No changes were made.".into(),
                executed: false,
                tool: ToolDef::default(),
                preview: String::new(),
                output: None,
                duration_ms: 0,
                action: String::new(),
            };
            self.record_decision(auth, session_id, &outcome).await;
            return Ok(outcome);
        };
        let business_id = auth.map(|user| user.business_id).unwrap_or(0);
        let user_id = auth.map(|user| user.user_id).unwrap_or(0);
        if business_id <= 0 || user_id <= 0 {
            let outcome = ToolDecisionOutcome {
                tool_call_id: tool_call_id.to_string(),
                status: "error".into(),
                message: "Authentication is required to approve or deny this action.".into(),
                executed: false,
                tool,
                preview: String::new(),
                output: None,
                duration_ms: 0,
                action: String::new(),
            };
            self.record_decision(auth, session_id, &outcome).await;
            return Ok(outcome);
        }
        let normalized = normalize_tool_input(tool.name, &input);
        let mut proposal = tool_proposal(&tool, &normalized, "");
        let outcome = if decision == "deny" {
            match pending_tool_approvals::consume(
                business_id,
                user_id,
                tool_call_id,
                &tool,
                &normalized,
                None,
            ) {
                Err(_) => ToolDecisionOutcome {
                    tool_call_id: tool_call_id.to_string(),
                    status: "error".into(),
                    message: "This tool proposal is no longer valid. No changes were made.".into(),
                    executed: false,
                    tool,
                    preview: String::new(),
                    output: None,
                    duration_ms: 0,
                    action: String::new(),
                },
                Ok(shown) => ToolDecisionOutcome {
                    tool_call_id: tool_call_id.to_string(),
                    status: "denied".into(),
                    message: "Tool request denied. No changes were made.".into(),
                    executed: false,
                    tool,
                    preview: shown.prompt,
                    output: None,
                    duration_ms: 0,
                    action: shown.action,
                },
            }
        } else {
            let parsed_mode = parse_mode(mode);
            if !tool_allowed_for_mode(parsed_mode, &tool) {
                ToolDecisionOutcome {
                    tool_call_id: tool_call_id.to_string(),
                    status: "error".into(),
                    message: "This mode cannot run that action. Switch to Agent mode for changes."
                        .into(),
                    executed: false,
                    tool,
                    preview: proposal.prompt.clone(),
                    output: None,
                    duration_ms: 0,
                    action: String::new(),
                }
            } else if validate_tool_invocation(parsed_mode, &tool, &normalized).is_err() {
                ToolDecisionOutcome {
                    tool_call_id: tool_call_id.to_string(),
                    status: "error".into(),
                    message: "The requested tool inputs were invalid. No changes were made.".into(),
                    executed: false,
                    tool,
                    preview: proposal.prompt.clone(),
                    output: None,
                    duration_ms: 0,
                    action: String::new(),
                }
            } else {
                let consumed = pending_tool_approvals::consume(
                    business_id,
                    user_id,
                    tool_call_id,
                    &tool,
                    &normalized,
                    Some(parsed_mode),
                );
                match consumed {
                    Err(_) => ToolDecisionOutcome {
                        tool_call_id: tool_call_id.to_string(),
                        status: "error".into(),
                        message: "This tool proposal is no longer valid or was already used. No changes were made.".into(),
                        executed: false,
                        tool,
                        preview: proposal.prompt.clone(),
                        output: None,
                        duration_ms: 0,
                        action: String::new(),
                    },
                    Ok(shown) => {
                        proposal = shown;
                        let message = if tool.scope == "write" {
                            "Approved, but this write capability has no server executor yet. No changes were made."
                        } else {
                            "Approved, but this capability is not available in the current server configuration. No changes were made."
                        };
                        ToolDecisionOutcome {
                            tool_call_id: tool_call_id.to_string(),
                            status: "error".into(),
                            message: message.into(),
                            executed: false,
                            tool,
                            preview: proposal.prompt.clone(),
                            output: None,
                            duration_ms: 0,
                            action: proposal.action.clone(),
                        }
                    }
                }
            }
        };
        self.record_decision(auth, session_id, &outcome).await;
        Ok(outcome)
    }

    async fn record_decision(
        &self,
        auth: Option<&AuthUser>,
        session_id: &str,
        outcome: &ToolDecisionOutcome,
    ) {
        let Some(user) = auth else {
            return;
        };
        if user.user_id <= 0 {
            return;
        }
        let session_id = session_id.trim();
        if session_id.is_empty() {
            return;
        }
        let note = decision_note(outcome);
        if note.is_empty() {
            return;
        }
        let session = match self
            .repository
            .get_chat_session(session_id, user.user_id, user.business_id)
            .await
        {
            Ok(Some(session)) => session,
            _ => return,
        };
        let tokens = (note.len() / 4) as i32;
        let _ = self
            .repository
            .create_message(
                &session.session_id,
                user.user_id,
                "assistant",
                &note,
                tokens,
            )
            .await;
    }

    pub async fn rate_reply(
        &self,
        auth: Option<&AuthUser>,
        session_id: &str,
        message_id: &str,
        rating: &str,
        reason: &str,
    ) -> Result<bool, CaretError> {
        let Some(user) = auth.filter(|user| user.user_id > 0) else {
            return Err(CaretError::PermissionDenied);
        };
        if session_id.trim().is_empty() {
            return Err(CaretError::bad_request("session_id is required"));
        }
        let rating = rating.trim().to_lowercase();
        if rating != "up" && rating != "down" && rating != "clear" {
            return Err(CaretError::bad_request("rating must be up, down or clear"));
        }
        self.record_reply_feedback(user, session_id, message_id, &rating, reason)
            .await?;
        Ok(true)
    }

    async fn record_reply_feedback(
        &self,
        user: &AuthUser,
        session_id: &str,
        message_id: &str,
        rating: &str,
        reason: &str,
    ) -> Result<i64, CaretError> {
        let rating = rating.trim().to_lowercase();
        let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
        if !matches!(rating.as_str(), "up" | "down" | "clear" | "correction") {
            return Err(CaretError::BadRequest(
                "rating must be up, down, clear or correction, with a reason under 1,000 characters"
                    .into(),
            ));
        }
        if reason.chars().count() > MAX_FEEDBACK_REASON_RUNES
            || (rating == "correction" && reason.is_empty())
        {
            return Err(CaretError::BadRequest(
                "rating must be up, down, clear or correction, with a reason under 1,000 characters"
                    .into(),
            ));
        }
        let Some(chat) = self
            .repository
            .get_chat_session(session_id.trim(), user.user_id, user.business_id)
            .await
            .map_err(internal)?
        else {
            return Err(CaretError::not_found("reply not found"));
        };
        let messages = self
            .repository
            .context_messages(&chat.session_id)
            .await
            .map_err(internal)?;
        let Some((prompt, reply)) = rated_exchange(&messages, message_id) else {
            return Err(CaretError::not_found("reply not found"));
        };
        let feedback = ReplyFeedback {
            session_id: chat.session_id,
            message_id: reply.id,
            rating,
            reason,
            prompt: clip_end(&prompt.content, FEEDBACK_EXCERPT_BYTES),
            reply: clip_middle(&reply.content, FEEDBACK_EXCERPT_BYTES),
        };
        self.repository
            .save_reply_feedback(user.user_id, &feedback)
            .await
            .map_err(internal)?;
        self.repository
            .pending_reply_feedback_count(user.user_id)
            .await
            .map_err(internal)
    }

    pub async fn stop_reply(
        &self,
        auth: Option<&AuthUser>,
        session_id: &str,
    ) -> Result<bool, CaretError> {
        let Some(user) = auth.filter(|user| user.user_id > 0) else {
            return Err(CaretError::PermissionDenied);
        };
        if session_id.trim().is_empty() {
            return Err(CaretError::bad_request("session_id is required"));
        }
        Ok(active_replies::stop(user.user_id, session_id))
    }

    fn require_admin(auth: Option<&AuthUser>) -> Result<&AuthUser, CaretError> {
        let Some(user) = auth else {
            return Err(CaretError::PermissionDenied);
        };
        if user.business_id <= 0 || !user.is_business_admin() {
            return Err(CaretError::PermissionDenied);
        }
        Ok(user)
    }

    fn require_member(auth: Option<&AuthUser>) -> Result<&AuthUser, CaretError> {
        let Some(user) = auth else {
            return Err(CaretError::PermissionDenied);
        };
        if user.business_id <= 0 || user.user_id <= 0 {
            return Err(CaretError::PermissionDenied);
        }
        Ok(user)
    }

    pub async fn get_buddy_settings(
        &self,
        auth: Option<&AuthUser>,
    ) -> Result<BuddySettings, CaretError> {
        let user = Self::require_admin(auth)?;
        let settings = self
            .repository
            .buddy_settings(user.business_id)
            .await
            .map_err(internal)?;
        Ok(settings.unwrap_or(BuddySettings {
            interval_minutes: 60,
            daily_run_cap: 24,
            ..Default::default()
        }))
    }

    pub async fn put_buddy_settings(
        &self,
        auth: Option<&AuthUser>,
        enabled: bool,
        instructions: &str,
        interval_minutes: i64,
        daily_run_cap: i64,
    ) -> Result<BuddySettings, CaretError> {
        let user = Self::require_admin(auth)?;
        if !(15..=1440).contains(&interval_minutes)
            || !(1..=96).contains(&daily_run_cap)
            || instructions.len() > 65535
        {
            return Err(CaretError::bad_request("invalid buddy settings"));
        }
        let settings = BuddySettings {
            business_id: user.business_id,
            run_as_user_id: user.user_id,
            enabled,
            instructions: instructions.trim().to_string(),
            interval_minutes,
            daily_run_cap,
        };
        self.repository
            .save_buddy_settings(&settings)
            .await
            .map_err(internal)?;
        Ok(settings)
    }

    pub async fn list_buddy_runs(
        &self,
        auth: Option<&AuthUser>,
    ) -> Result<Vec<BuddyRun>, CaretError> {
        let user = Self::require_admin(auth)?;
        self.repository
            .buddy_runs(user.business_id)
            .await
            .map_err(internal)
    }

    pub async fn list_buddy_actions(
        &self,
        auth: Option<&AuthUser>,
        status: &str,
    ) -> Result<Vec<BuddyAction>, CaretError> {
        let user = Self::require_admin(auth)?;
        if !matches!(
            status,
            "" | "pending" | "approved" | "denied" | "executed" | "failed" | "expired"
        ) {
            return Err(CaretError::bad_request("invalid action status"));
        }
        self.repository
            .buddy_actions(user.business_id, status)
            .await
            .map_err(internal)
    }

    pub async fn decide_buddy_action(
        &self,
        auth: Option<&AuthUser>,
        action_id: i64,
        decision: &str,
    ) -> Result<BuddyAction, CaretError> {
        let user = Self::require_admin(auth)?;
        let decision = decision.trim().to_lowercase();
        if action_id <= 0 || (decision != "approve" && decision != "deny") {
            return Err(CaretError::bad_request("invalid action decision"));
        }
        let Some(mut action) = self
            .repository
            .buddy_action(user.business_id, action_id)
            .await
            .map_err(internal)?
        else {
            return Err(CaretError::not_found("action not found"));
        };
        let status = if decision == "approve" {
            "approved"
        } else {
            "denied"
        };
        let claimed = self
            .repository
            .claim_buddy_action(user.business_id, action.id, user.user_id, status)
            .await
            .map_err(internal)?;
        if !claimed {
            return Err(CaretError::conflict(
                "action is expired or no longer pending",
            ));
        }
        if decision == "approve" {
            let mut result = Map::new();
            let mut final_status = "failed";
            match tool_by_name(&action.tool_name) {
                Some(tool) if tool.scope == "write" => {
                    let parsed_input = match &action.input {
                        Value::Object(object) => Some(object.clone()),
                        _ => None,
                    };
                    match parsed_input {
                        None => {
                            result.insert(
                                "error".into(),
                                Value::String("invalid stored input".into()),
                            );
                        }
                        Some(input) => {
                            let normalized = normalize_tool_input(tool.name, &input);
                            if validate_tool_invocation(CaretMode::Agent, &tool, &normalized)
                                .is_err()
                            {
                                result.insert(
                                    "error".into(),
                                    Value::String("invalid stored input".into()),
                                );
                            } else {
                                match self.execute_buddy_tool(user, tool.name, &normalized).await {
                                    Some(Ok(output)) => {
                                        if let Value::Object(output) = output {
                                            result = output;
                                            final_status = "executed";
                                        } else {
                                            result.insert(
                                                "error".into(),
                                                Value::String("tool is unavailable".into()),
                                            );
                                        }
                                    }
                                    Some(Err(message)) => {
                                        result.insert("error".into(), Value::String(message));
                                    }
                                    None => {
                                        result.insert(
                                            "error".into(),
                                            Value::String("tool is unavailable".into()),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {
                    result.insert("error".into(), Value::String("tool is unavailable".into()));
                }
            }
            let raw = Value::Object(result);
            self.repository
                .finish_buddy_action(
                    user.business_id,
                    action.id,
                    user.user_id,
                    final_status,
                    &raw,
                )
                .await
                .map_err(internal)?;
        }
        action = self
            .repository
            .buddy_action(user.business_id, action.id)
            .await
            .map_err(internal)?
            .ok_or_else(|| internal("action missing after decision"))?;
        Ok(action)
    }

    pub async fn get_buddy_thread(
        &self,
        auth: Option<&AuthUser>,
    ) -> Result<BuddyThreadOutcome, CaretError> {
        let user = Self::require_member(auth)?;
        let session_id = self
            .ensure_buddy_thread(user.business_id, user.user_id)
            .await?;
        let mut last_post_at = None;
        if let Ok(Some(session)) = self
            .repository
            .get_chat_session(&session_id, user.user_id, user.business_id)
            .await
        {
            if let Ok(Some(at)) = self
                .repository
                .latest_assistant_at(&session.session_id)
                .await
            {
                last_post_at = Some(at);
            }
        }
        Ok(BuddyThreadOutcome {
            session_id,
            last_post_at,
        })
    }

    async fn ensure_buddy_thread(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<String, CaretError> {
        let session_id = format!("buddy-{business_id}-{user_id}");
        match self
            .repository
            .get_chat_session(&session_id, user_id, business_id)
            .await
            .map_err(internal)?
        {
            Some(_) => return Ok(session_id),
            None => {}
        }
        let metadata = serde_json::json!({"business_id": business_id, "buddy": true}).to_string();
        match self
            .repository
            .create_chat_session(&session_id, user_id, "Caret Buddy", &metadata, business_id)
            .await
        {
            Ok(Some(_)) => Ok(session_id),
            Ok(None) => Err(internal("failed to create buddy chat")),
            Err(_) => match self
                .repository
                .get_chat_session(&session_id, user_id, business_id)
                .await
            {
                Ok(Some(_)) => Ok(session_id),
                _ => Err(internal("failed to create buddy chat")),
            },
        }
    }

    pub async fn list_buddy_routines(
        &self,
        auth: Option<&AuthUser>,
    ) -> Result<Vec<BuddyRoutine>, CaretError> {
        let user = Self::require_member(auth)?;
        self.repository
            .buddy_routines(user.business_id, user.user_id)
            .await
            .map_err(internal)
    }

    pub async fn set_buddy_routine_enabled(
        &self,
        auth: Option<&AuthUser>,
        id: i64,
        enabled: bool,
    ) -> Result<BuddyRoutine, CaretError> {
        let user = Self::require_member(auth)?;
        let Some(mut routine) = self
            .repository
            .buddy_routine(user.business_id, user.user_id, id)
            .await
            .map_err(internal)?
        else {
            return Err(CaretError::not_found("routine not found"));
        };
        let mut rescheduled = false;
        if enabled && !routine.enabled {
            rescheduled = true;
        }
        routine.enabled = enabled;
        if rescheduled || routine.next_run_at.is_none() {
            routine.next_run_at = Some(first_run_at(None, routine.every_minutes));
        }
        self.repository
            .update_buddy_routine(&routine)
            .await
            .map_err(|error| {
                if error == ROUTINE_NOT_FOUND {
                    CaretError::not_found("routine not found")
                } else {
                    internal(error)
                }
            })?;
        Ok(routine)
    }

    pub async fn delete_buddy_routine(
        &self,
        auth: Option<&AuthUser>,
        id: i64,
    ) -> Result<(), CaretError> {
        let user = Self::require_member(auth)?;
        self.repository
            .delete_buddy_routine(user.business_id, user.user_id, id)
            .await
            .map_err(|error| {
                if error == ROUTINE_NOT_FOUND {
                    CaretError::not_found("routine not found")
                } else {
                    internal(error)
                }
            })
    }

    async fn execute_buddy_tool(
        &self,
        user: &AuthUser,
        name: &str,
        input: &Map<String, Value>,
    ) -> Option<Result<Value, String>> {
        match name {
            "buddy.create_routine" => Some(self.create_routine_tool(user, input).await),
            "buddy.update_routine" => Some(self.update_routine_tool(user, input).await),
            "buddy.delete_routine" => Some(self.delete_routine_tool(user, input).await),
            _ => None,
        }
    }

    async fn create_routine_tool(
        &self,
        user: &AuthUser,
        input: &Map<String, Value>,
    ) -> Result<Value, String> {
        let name = input_string(input, &["name", "title"]);
        let instructions = input_string(input, &["instructions", "task", "prompt"]);
        let every = input_int(input, &["every_minutes", "interval_minutes"]);
        if name.is_empty() || instructions.is_empty() {
            return Err("a routine needs a name and instructions".into());
        }
        if !(15..=43200).contains(&every) {
            return Err(
                "a routine can run at most every 15 minutes and at least once a month".into(),
            );
        }
        let requested = input_time(input, &["first_run_at", "next_run_at", "start_at"])?;
        let now = Utc::now().naive_utc();
        if requested.is_some_and(|time| time > now + Duration::days(365)) {
            return Err("a routine has to start within a year".into());
        }
        let next = first_run_at(requested, every);
        let requested = BuddyRoutine {
            business_id: user.business_id,
            user_id: user.user_id,
            name: truncate_chars(&name, 120),
            instructions,
            every_minutes: every,
            enabled: true,
            next_run_at: Some(next),
            ..Default::default()
        };
        let routine = self
            .repository
            .create_buddy_routine(&requested)
            .await
            .map_err(|error| format!("create routine: {error}"))?;
        let mut output = Map::new();
        output.insert("routine".into(), routine_tool_output(&routine));
        output.insert(
            "message".into(),
            Value::String(
                "Routine created. Results will be posted in the Caret Buddy chat.".into(),
            ),
        );
        Ok(Value::Object(output))
    }

    async fn update_routine_tool(
        &self,
        user: &AuthUser,
        input: &Map<String, Value>,
    ) -> Result<Value, String> {
        let id = input_int(input, &["id", "routine_id"]);
        if id <= 0 {
            return Err("say which routine to change by its id (from buddy.routines)".into());
        }
        let Some(mut routine) = self
            .repository
            .buddy_routine(user.business_id, user.user_id, id)
            .await
            .map_err(|error| error.to_string())?
        else {
            return Err(format!("no routine {id}; list them with buddy.routines"));
        };
        let name = input_string(input, &["name"]);
        if !name.is_empty() {
            routine.name = truncate_chars(&name, 120);
        }
        let instructions = input_string(input, &["instructions"]);
        if !instructions.is_empty() {
            routine.instructions = instructions;
        }
        let requested_run = input_time(input, &["next_run_at", "first_run_at"])?;
        let now = Utc::now().naive_utc();
        if requested_run.is_some_and(|time| time > now + Duration::days(365)) {
            return Err("a routine has to start within a year".into());
        }
        let mut rescheduled = requested_run.is_some();
        let every = input_int(input, &["every_minutes", "interval_minutes"]);
        if every > 0 {
            if !(15..=43200).contains(&every) {
                return Err(
                    "a routine can run at most every 15 minutes and at least once a month".into(),
                );
            }
            rescheduled = rescheduled || routine.every_minutes != every;
            routine.every_minutes = every;
        }
        if let Some(enabled) = input.get("enabled").and_then(Value::as_bool) {
            rescheduled = rescheduled || (enabled && !routine.enabled);
            routine.enabled = enabled;
        }
        if rescheduled || routine.next_run_at.is_none() {
            routine.next_run_at = Some(first_run_at(requested_run, routine.every_minutes));
        }
        self.repository
            .update_buddy_routine(&routine)
            .await
            .map_err(|error| {
                if error == ROUTINE_NOT_FOUND {
                    format!("no routine {id}; list them with buddy.routines")
                } else {
                    error
                }
            })?;
        let mut output = Map::new();
        output.insert("routine".into(), routine_tool_output(&routine));
        Ok(Value::Object(output))
    }

    async fn delete_routine_tool(
        &self,
        user: &AuthUser,
        input: &Map<String, Value>,
    ) -> Result<Value, String> {
        let id = input_int(input, &["id", "routine_id"]);
        self.repository
            .delete_buddy_routine(user.business_id, user.user_id, id)
            .await
            .map_err(|error| {
                if error == ROUTINE_NOT_FOUND {
                    format!("no routine {id}; list them with buddy.routines")
                } else {
                    error
                }
            })?;
        let mut output = Map::new();
        output.insert("deleted_id".into(), Value::from(id));
        Ok(Value::Object(output))
    }
}

fn input_string(input: &Map<String, Value>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(Value::String(value)) = input.get(*key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    String::new()
}

fn input_int(input: &Map<String, Value>, keys: &[&str]) -> i64 {
    for key in keys {
        let Some(value) = input.get(*key) else {
            continue;
        };
        match value {
            Value::Number(number) => {
                if let Some(integer) = number.as_i64() {
                    if integer > 0 && integer < i64::from(i32::MAX) {
                        return integer;
                    }
                } else if let Some(float) = number.as_f64() {
                    if float > 0.0 && float < f64::from(i32::MAX) {
                        return float as i64;
                    }
                }
            }
            _ => {}
        }
    }
    0
}

fn input_time(input: &Map<String, Value>, keys: &[&str]) -> Result<Option<NaiveDateTime>, String> {
    let value = input_string(input, keys);
    if value.is_empty() {
        return Ok(None);
    }
    let parsed = chrono::DateTime::parse_from_rfc3339(&value).map_err(|_| {
        "give the time as RFC3339 with its offset, e.g. 2026-10-31T20:30:00+03:00".to_string()
    })?;
    Ok(Some(parsed.with_timezone(&Utc).naive_utc()))
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

fn routine_tool_output(routine: &BuddyRoutine) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), Value::from(routine.id));
    out.insert("name".into(), Value::String(routine.name.clone()));
    out.insert(
        "instructions".into(),
        Value::String(routine.instructions.clone()),
    );
    out.insert("every_minutes".into(), Value::from(routine.every_minutes));
    out.insert("enabled".into(), Value::Bool(routine.enabled));
    if routine.enabled {
        if let Some(next) = &routine.next_run_at {
            out.insert("next_run_at".into(), Value::String(format_stamp(next)));
        }
    }
    if let Some(last) = &routine.last_run_at {
        out.insert("last_run_at".into(), Value::String(format_stamp(last)));
    }
    Value::Object(out)
}

fn internal(error: impl ToString) -> CaretError {
    CaretError::Internal(error.to_string())
}

fn decision_note(outcome: &ToolDecisionOutcome) -> String {
    let action = outcome.action.trim().trim_end_matches('.').to_string();
    let message = outcome.message.trim().to_string();
    if action.is_empty() {
        return message;
    }
    if outcome.status == "denied" {
        return format!("Skipped at your request: {action}. No changes were made.");
    }
    if outcome.executed {
        let message = if message == "Tool executed successfully." {
            String::new()
        } else {
            message
        };
        return format!("Done: {action}. {message}").trim().to_string();
    }
    format!("Not done: {action}. {message}").trim().to_string()
}

fn rated_exchange(
    messages: &[ConversationMessage],
    message_id: &str,
) -> Option<(ConversationMessage, ConversationMessage)> {
    let mut ordered = messages.to_vec();
    ordered.sort_by_key(|message| message.id);
    let mut target: Option<usize> = None;
    if let Ok(id) = message_id.trim().parse::<i64>() {
        for (index, message) in ordered.iter().enumerate() {
            if message.id == id && message.role.eq_ignore_ascii_case("assistant") {
                target = Some(index);
            }
        }
    }
    let target = target.or_else(|| {
        ordered
            .iter()
            .rposition(|message| message.role.eq_ignore_ascii_case("assistant"))
    })?;
    let mut prompt = ConversationMessage::default();
    for message in ordered[..target].iter().rev() {
        if message.role.eq_ignore_ascii_case("user") {
            prompt = message.clone();
            break;
        }
    }
    Some((prompt, ordered[target].clone()))
}

fn clip_middle(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    const MARKER: &str = "\n[... middle of message omitted ...]\n";
    let head = valid_utf8_prefix(value, (max_bytes - MARKER.len()) * 2 / 3);
    let tail = valid_utf8_suffix(value, max_bytes - MARKER.len() - head.len());
    format!("{head}{MARKER}{tail}")
}

fn clip_end(value: &str, max_bytes: usize) -> String {
    if value.len() <= max_bytes {
        return value.to_string();
    }
    format!("{}...", valid_utf8_prefix(value, max_bytes - 3))
}

fn valid_utf8_prefix(value: &str, max_bytes: usize) -> &str {
    if max_bytes <= 0 {
        return "";
    }
    if value.len() <= max_bytes {
        return value;
    }
    let mut end = max_bytes;
    while end > 0 && !value.is_char_boundary(end) {
        end -= 1;
    }
    &value[..end]
}

fn valid_utf8_suffix(value: &str, max_bytes: usize) -> &str {
    if max_bytes <= 0 {
        return "";
    }
    if value.len() <= max_bytes {
        return value;
    }
    let mut start = value.len() - max_bytes;
    while start < value.len() && !value.is_char_boundary(start) {
        start += 1;
    }
    &value[start..]
}

fn first_run_at(requested: Option<NaiveDateTime>, every_minutes: i64) -> NaiveDateTime {
    let now = Utc::now().naive_utc();
    if let Some(requested) = requested {
        if requested > now {
            return requested;
        }
    }
    now + Duration::minutes(every_minutes)
}

pub fn format_stamp(value: &NaiveDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn format_optional_stamp(value: &Option<NaiveDateTime>) -> String {
    value.as_ref().map(format_stamp).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::buddy_enabled_value;

    #[test]
    fn kill_switch_matches_go_false_words() {
        for raw in ["0", "f", "false", "FALSE", "no", "off", " Off "] {
            assert!(!buddy_enabled_value(raw), "{raw} should disable");
        }
        for raw in ["", "1", "true", "yes", "on", "anything"] {
            assert!(buddy_enabled_value(raw), "{raw} should enable");
        }
    }
}
