use std::sync::Arc;
use std::sync::LazyLock;

use onion_platform::backplane::Backplane;
use regex::Regex;

use crate::memory::domain::{ChatMessage, ChatSession, MemoryError, Project, UserMemory};
use crate::memory::repo::{collapse_whitespace, MemoryRepository};

#[derive(Clone)]
pub struct MemoryService {
    pub repo: MemoryRepository,
    pub backplane: Arc<Backplane>,
}

const MAX_PROJECT_CONTEXT_BYTES: usize = 12000;

fn native_call_start_re() -> &'static Regex {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<\s*/?(?:\s*[｜|])+\s*DSML(?:\s*[｜|])+").expect("valid regex")
    });
    &PATTERN
}

fn native_call_tag_re() -> &'static Regex {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<\s*(/?)(?:\s*[｜|])+\s*DSML(?:\s*[｜|])+\s*([^\s>/｜|]+)([^<>]*)>")
            .expect("valid regex")
    });
    &PATTERN
}

fn native_call_end(text: &str) -> usize {
    if let Some(tag) = native_call_tag_re().find(text) {
        if tag.start() == 0 {
            let captures = native_call_tag_re()
                .captures(text)
                .expect("matched capture");
            let closing = captures.get(1).map(|value| value.as_str()).unwrap_or("");
            if closing == "/" {
                return tag.end();
            }
            let name = captures.get(2).map(|value| value.as_str()).unwrap_or("");
            for candidate in native_call_tag_re().captures_iter(&text[tag.end()..]) {
                let candidate_closing = candidate.get(1).map(|value| value.as_str()).unwrap_or("");
                let candidate_name = candidate.get(2).map(|value| value.as_str()).unwrap_or("");
                if candidate_closing == "/" && candidate_name == name {
                    let matched = candidate.get(0).expect("full match");
                    return tag.end() + matched.end();
                }
            }
            return text.len();
        }
    }
    if let Some(start) = native_call_start_re().find(text) {
        if start.start() == 0 {
            return start.end();
        }
    }
    text.len()
}

pub fn strip_native_tool_calls(mut text: &str) -> String {
    let mut out = String::new();
    loop {
        let Some(start) = native_call_start_re().find(text) else {
            out.push_str(text);
            return out;
        };
        out.push_str(&text[..start.start()]);
        let slice = &text[start.start()..];
        let end = native_call_end(slice);
        if end == 0 {
            out.push_str(slice);
            return out;
        }
        text = &slice[end..];
    }
}

fn parse_metadata_map(
    raw: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, MemoryError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return Ok(serde_json::Map::new());
    }
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Object(map)) => Ok(map),
        _ => Err(MemoryError::Other(
            "failed to parse session metadata".into(),
        )),
    }
}

fn session_metadata_bool(raw: &str, key: &str) -> bool {
    if raw.is_empty() || raw.trim() == "null" {
        return false;
    }
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Object(map)) => {
            matches!(map.get(key), Some(serde_json::Value::Bool(true)))
        }
        _ => false,
    }
}

fn session_metadata_string(raw: &str, key: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::Object(map)) => match map.get(key) {
            Some(serde_json::Value::String(value)) => value.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn metadata_raw_json(raw: &str, key: &str) -> String {
    if serde_json::from_str::<serde_json::Value>(raw).is_err() {
        return String::new();
    }
    let bytes = raw.as_bytes();
    let mut index = 0usize;
    let skip_ws = |index: &mut usize| {
        while *index < bytes.len() && matches!(bytes[*index], b' ' | b'\t' | b'\r' | b'\n') {
            *index += 1;
        }
    };
    skip_ws(&mut index);
    if bytes.get(index) != Some(&b'{') {
        return String::new();
    }
    index += 1;
    loop {
        skip_ws(&mut index);
        match bytes.get(index) {
            Some(&b'}') => return String::new(),
            Some(&b',') => {
                index += 1;
                continue;
            }
            Some(&b'"') => {}
            _ => return String::new(),
        }
        let key_start = index;
        index += 1;
        while index < bytes.len() {
            match bytes[index] {
                b'\\' => index += 2,
                b'"' => {
                    index += 1;
                    break;
                }
                _ => index += 1,
            }
        }
        let key_end = index;
        let key_literal = &raw[key_start..key_end];
        skip_ws(&mut index);
        if bytes.get(index) != Some(&b':') {
            return String::new();
        }
        index += 1;
        skip_ws(&mut index);
        let value_start = index;
        let mut depth = 0usize;
        let mut in_string = false;
        while index < bytes.len() {
            let byte = bytes[index];
            if in_string {
                if byte == b'\\' {
                    index += 2;
                    continue;
                }
                if byte == b'"' {
                    in_string = false;
                }
                index += 1;
                continue;
            }
            match byte {
                b'"' => {
                    in_string = true;
                    index += 1;
                }
                b'{' | b'[' => {
                    depth += 1;
                    index += 1;
                }
                b'}' | b']' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    index += 1;
                }
                b',' if depth == 0 => break,
                _ => index += 1,
            }
        }
        let value_end = index;
        if serde_json::from_str::<String>(key_literal).ok().as_deref() == Some(key) {
            return raw[value_start..value_end]
                .trim_end_matches([' ', '\t', '\r', '\n'])
                .to_string();
        }
    }
}

fn message_response_ms(raw: &str) -> i32 {
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return 0;
    };
    let Some(value) = map.get("response_ms").and_then(serde_json::Value::as_i64) else {
        return 0;
    };
    if value <= 0 {
        0
    } else {
        value.min(i64::from(i32::MAX)) as i32
    }
}

fn without_call_markup(content: String, blocks: String) -> (String, String) {
    if !native_call_start_re().is_match(&content) {
        return (content, blocks);
    }
    let clean_content = strip_native_tool_calls(&content).trim().to_string();
    let steps: Option<Vec<serde_json::Value>> =
        match serde_json::from_str::<serde_json::Value>(&blocks) {
            Ok(serde_json::Value::Null) => {
                return (clean_content, "null".to_string());
            }
            Ok(serde_json::Value::Array(values))
                if values
                    .iter()
                    .all(|value| value.is_object() || value.is_null()) =>
            {
                Some(values)
            }
            _ => None,
        };
    let Some(steps) = steps else {
        return (clean_content, String::new());
    };
    let mut cleaned = Vec::with_capacity(steps.len());
    for mut step in steps {
        if let Some(map) = step.as_object_mut() {
            match map.get("content") {
                Some(serde_json::Value::String(text)) => {
                    let stripped = strip_native_tool_calls(text);
                    map.insert("content".into(), serde_json::Value::String(stripped));
                }
                Some(serde_json::Value::Null) => {
                    map.insert("content".into(), serde_json::Value::String(String::new()));
                }
                _ => {}
            }
        }
        cleaned.push(step);
    }
    match serde_json::to_string(&cleaned) {
        Ok(blocks) => (clean_content, blocks),
        Err(_) => (clean_content, String::new()),
    }
}

fn memory_origin(memory: &UserMemory) -> String {
    if memory.memory_type == "lesson" {
        "feedback".to_string()
    } else if memory.key.starts_with("learned_") {
        "chat".to_string()
    } else {
        String::new()
    }
}

impl MemoryService {
    pub fn new(repo: MemoryRepository, backplane: Arc<Backplane>) -> Self {
        Self { repo, backplane }
    }

    async fn invalidate_user(&self, user_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:user:{user_id}:*")])
            .await;
    }

    pub async fn list_user_sessions(
        &self,
        user_id: i64,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ChatSession>, MemoryError> {
        if user_id <= 0 {
            return Err(MemoryError::Other("user id is required".into()));
        }
        self.repo
            .list_user_sessions(user_id, business_id, limit, offset)
            .await
    }

    pub async fn session_messages(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Vec<ChatMessage>, MemoryError> {
        self.repo
            .get_chat_session(session_id, user_id, business_id)
            .await?;
        self.repo.context_messages(session_id).await
    }

    pub async fn delete_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        let result = self
            .repo
            .delete_chat_session(session_id, user_id, business_id)
            .await;
        self.invalidate_user(user_id).await;
        result
    }

    pub async fn rename_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
        title: &str,
    ) -> Result<ChatSession, MemoryError> {
        let session = self
            .repo
            .get_chat_session(session_id, user_id, business_id)
            .await?;
        let result = self
            .repo
            .update_chat_session(&session, title, &session.summary, &session.metadata)
            .await;
        self.invalidate_user(user_id).await;
        result
    }

    pub async fn set_session_pinned(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
        pinned: bool,
    ) -> Result<ChatSession, MemoryError> {
        let session = self
            .repo
            .get_chat_session(session_id, user_id, business_id)
            .await?;
        let mut metadata = parse_metadata_map(&session.metadata)?;
        metadata.insert("pinned".into(), serde_json::Value::Bool(pinned));
        let encoded = serde_json::to_string(&serde_json::Value::Object(metadata))
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        let result = self
            .repo
            .update_chat_session(&session, &session.title, &session.summary, &encoded)
            .await;
        self.invalidate_user(user_id).await;
        result
    }

    pub async fn list_projects(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<Vec<Project>, MemoryError> {
        self.repo.list_projects(user_id, business_id).await
    }

    pub async fn save_project(
        &self,
        mut project: Project,
        user_id: i64,
        business_id: i64,
    ) -> Result<Project, MemoryError> {
        project.name = project.name.trim().to_string();
        if project.name.is_empty()
            || project.name.chars().count() > 120
            || project.context.len() > MAX_PROJECT_CONTEXT_BYTES
        {
            return Err(MemoryError::InvalidInput(
                "invalid project name or context".into(),
            ));
        }
        const ICONS: &[&str] = &[
            "folder",
            "briefcase",
            "shopping-bag",
            "heart",
            "book",
            "coffee",
            "globe",
            "code",
            "lightbulb",
            "plane",
            "leaf",
            "music",
        ];
        const COLORS: &[&str] = &[
            "neutral", "red", "orange", "amber", "green", "blue", "violet", "pink",
        ];
        if !ICONS.contains(&project.icon.as_str()) || !COLORS.contains(&project.color.as_str()) {
            return Err(MemoryError::InvalidInput(
                "invalid project icon or color".into(),
            ));
        }
        let create = project.id.is_empty();
        if create {
            project.id = uuid::Uuid::new_v4().to_string();
        } else if uuid::Uuid::parse_str(&project.id).is_err() {
            return Err(MemoryError::InvalidInput("invalid project ID".into()));
        }
        self.repo
            .save_project(&project, user_id, business_id, create)
            .await
    }

    pub async fn archive_project(
        &self,
        id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        let result = self.repo.archive_project(id, user_id, business_id).await;
        self.invalidate_user(user_id).await;
        result
    }

    pub async fn set_chat_project(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
        project_id: &str,
    ) -> Result<(), MemoryError> {
        let result = self
            .repo
            .set_chat_project(session_id, user_id, business_id, project_id)
            .await;
        self.invalidate_user(user_id).await;
        result
    }

    pub async fn list_memories(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<Vec<UserMemory>, MemoryError> {
        self.repo.list_memories(user_id, business_id).await
    }

    pub async fn save_memory(
        &self,
        id: i64,
        value: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<UserMemory, MemoryError> {
        let value = collapse_whitespace(value);
        if value.is_empty() || value.chars().count() > 500 || id < 0 {
            return Err(MemoryError::InvalidMemory);
        }
        let result = self
            .repo
            .save_memory(id, &value, user_id, business_id)
            .await;
        if result.is_ok() {
            self.invalidate_user(user_id).await;
        }
        result
    }

    pub async fn delete_memory(
        &self,
        id: i64,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        if id <= 0 {
            return Err(MemoryError::InvalidMemory);
        }
        let result = self.repo.delete_memory(id, user_id, business_id).await;
        if result.is_ok() {
            self.invalidate_user(user_id).await;
        }
        result
    }
}

pub fn chat_title(session: &ChatSession) -> String {
    if session.title.is_empty() {
        "Untitled chat".into()
    } else {
        session.title.clone()
    }
}

pub fn session_pinned(session: &ChatSession) -> bool {
    session_metadata_bool(&session.metadata, "pinned")
}

pub fn session_archived(session: &ChatSession) -> bool {
    session_metadata_bool(&session.metadata, "archived")
}

pub fn session_project_id(session: &ChatSession) -> String {
    session_metadata_string(&session.metadata, "project_id")
}

pub fn message_attachments_json(message: &ChatMessage) -> String {
    metadata_raw_json(&message.metadata, "images")
}

pub fn message_blocks_json(message: &ChatMessage) -> String {
    metadata_raw_json(&message.metadata, "blocks")
}

pub fn message_content_and_blocks(message: &ChatMessage) -> (String, String) {
    let content = message.content.clone();
    let blocks = message_blocks_json(message);
    if message.role == "assistant" {
        without_call_markup(content, blocks)
    } else {
        (content, blocks)
    }
}

pub fn message_response_ms_of(message: &ChatMessage) -> i32 {
    message_response_ms(&message.metadata)
}

pub fn memory_origin_of(memory: &UserMemory) -> String {
    memory_origin(memory)
}
