use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, Row, Transaction};

use crate::memory::domain::{ChatMessage, ChatSession, MemoryError, Project, UserMemory};

const CONTEXT_MESSAGE_LIMIT: i64 = 400;

fn row_to_session(row: &sqlx::mysql::MySqlRow) -> ChatSession {
    ChatSession {
        id: row.get(0),
        user_id: row.get(1),
        session_id: row.get(2),
        title: row.get::<Option<String>, _>(3).unwrap_or_default(),
        summary: row.get::<Option<String>, _>(4).unwrap_or_default(),
        metadata: row.get::<Option<String>, _>(5).unwrap_or_default(),
        created_at: row.get(6),
        updated_at: row.get(7),
        last_activity: row.get(8),
    }
}

fn row_to_message(row: &sqlx::mysql::MySqlRow) -> ChatMessage {
    ChatMessage {
        id: row.get(0),
        session_id: row.get(1),
        user_id: row.get(2),
        role: row.get(3),
        content: row.get(4),
        tokens_used: row.get::<Option<i64>, _>(5).unwrap_or_default() as i32,
        metadata: row.get::<Option<String>, _>(6).unwrap_or_default(),
        created_at: row.get(7),
    }
}

fn row_to_project(row: &sqlx::mysql::MySqlRow) -> Project {
    Project {
        id: row.get(0),
        name: row.get(1),
        icon: row.get(2),
        color: row.get(3),
        context: row.get(4),
        updated_at: row.get(5),
    }
}

fn row_to_memory(row: &sqlx::mysql::MySqlRow) -> UserMemory {
    UserMemory {
        id: row.get(0),
        user_id: row.get(1),
        memory_type: row.get(2),
        key: row.get(3),
        value: row.get(4),
        confidence: row.get::<Option<f64>, _>(5).unwrap_or_default(),
        source_session: row.get::<Option<String>, _>(6).unwrap_or_default(),
        created_at: row.get(7),
        updated_at: row.get(8),
    }
}

pub fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn should_derive_chat_title(title: &str) -> bool {
    matches!(
        title.trim(),
        "" | "Auto-generated session" | "Untitled chat"
    )
}

pub fn title_from_first_user_message(content: &str) -> String {
    let title = collapse_whitespace(content);
    if title.is_empty() {
        return String::new();
    }
    let runes: Vec<char> = title.chars().collect();
    if runes.len() <= 80 {
        title
    } else {
        format!("{}...", runes[..80].iter().collect::<String>())
    }
}

#[derive(Clone)]
pub struct MemoryRepository {
    pub pool: MySqlPool,
}

impl MemoryRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn default_business(&self, user_id: i64) -> Result<i64, MemoryError> {
        let value: Option<Option<i64>> =
            sqlx::query_scalar("SELECT business_id FROM users WHERE id = ? LIMIT 1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(value.flatten().unwrap_or(0))
    }

    fn metadata_business_id(metadata: &str) -> Result<i64, MemoryError> {
        let raw = metadata.trim();
        if raw.is_empty() {
            return Err(MemoryError::ChatNotFound);
        }
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|_| MemoryError::ChatNotFound)?;
        match value {
            serde_json::Value::Null => Ok(0),
            serde_json::Value::Object(map) => match map.get("business_id") {
                None | Some(serde_json::Value::Null) => Ok(0),
                Some(serde_json::Value::Number(number)) => {
                    number.as_i64().ok_or(MemoryError::ChatNotFound)
                }
                Some(_) => Err(MemoryError::ChatNotFound),
            },
            _ => Err(MemoryError::ChatNotFound),
        }
    }

    async fn get_chat_session_raw(
        &self,
        session_id: &str,
        user_id: i64,
    ) -> Result<Option<ChatSession>, MemoryError> {
        let row = sqlx::query(
            "SELECT id, user_id, session_id, title, summary, CAST(metadata AS CHAR), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at, CAST(last_activity AS DATETIME) AS last_activity \
             FROM chat_sessions WHERE session_id = ? AND user_id = ?",
        )
        .bind(session_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(row.as_ref().map(row_to_session))
    }

    pub async fn get_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<ChatSession, MemoryError> {
        let session = self
            .get_chat_session_raw(session_id, user_id)
            .await?
            .ok_or(MemoryError::ChatNotFound)?;
        if business_id > 0 {
            let scoped = Self::metadata_business_id(&session.metadata)?;
            if scoped == 0 {
                let legacy = self.default_business(user_id).await?;
                if legacy != business_id {
                    return Err(MemoryError::ChatNotFound);
                }
            } else if scoped != business_id {
                return Err(MemoryError::ChatNotFound);
            }
        }
        Ok(session)
    }

    pub async fn list_user_sessions(
        &self,
        user_id: i64,
        business_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ChatSession>, MemoryError> {
        let limit = if limit <= 0 {
            20
        } else if limit > 100 {
            100
        } else {
            limit
        };
        let offset = offset.max(0);
        let mut sessions = if business_id > 0 {
            let legacy = self.default_business(user_id).await?;
            let rows = sqlx::query(
                "SELECT id, user_id, session_id, title, summary, CAST(metadata AS CHAR), \
                        CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at, CAST(last_activity AS DATETIME) AS last_activity \
                 FROM chat_sessions WHERE user_id = ? AND session_id NOT LIKE 'buddy-%' AND ( \
                     CAST(JSON_UNQUOTE(JSON_EXTRACT(metadata,'$.business_id')) AS UNSIGNED) = ? OR \
                     ((metadata IS NULL OR JSON_EXTRACT(metadata,'$.business_id') IS NULL) AND ? = ?)) \
                 ORDER BY last_activity DESC LIMIT ? OFFSET ?",
            )
            .bind(user_id)
            .bind(business_id)
            .bind(legacy)
            .bind(business_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            rows.iter().map(row_to_session).collect::<Vec<_>>()
        } else {
            let rows = sqlx::query(
                "SELECT id, user_id, session_id, title, summary, CAST(metadata AS CHAR), \
                        CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at, CAST(last_activity AS DATETIME) AS last_activity \
                 FROM chat_sessions WHERE user_id = ? AND session_id NOT LIKE 'buddy-%' \
                 ORDER BY last_activity DESC LIMIT ? OFFSET ?",
            )
            .bind(user_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            let mut sessions = Vec::with_capacity(rows.len());
            for row in &rows {
                let session = row_to_session(row);
                match self
                    .get_chat_session(&session.session_id, user_id, business_id)
                    .await
                {
                    Ok(_) => sessions.push(session),
                    Err(MemoryError::ChatNotFound) => continue,
                    Err(error) => return Err(error),
                }
            }
            sessions
        };
        for session in &mut sessions {
            if should_derive_chat_title(&session.title) {
                if let Ok(Some(content)) =
                    self.first_user_message(&session.session_id, user_id).await
                {
                    let derived = title_from_first_user_message(&content);
                    if !derived.is_empty() {
                        session.title = derived;
                    }
                }
            }
        }
        Ok(sessions)
    }

    async fn first_user_message(
        &self,
        session_id: &str,
        user_id: i64,
    ) -> Result<Option<String>, MemoryError> {
        sqlx::query_scalar::<_, String>(
            "SELECT content FROM conversation_messages \
             WHERE session_id = ? AND user_id = ? AND role = 'user' \
             ORDER BY created_at ASC, id ASC LIMIT 1",
        )
        .bind(session_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))
    }

    pub async fn context_messages(
        &self,
        session_id: &str,
    ) -> Result<Vec<ChatMessage>, MemoryError> {
        let rows = sqlx::query(
            "SELECT id, session_id, user_id, role, content, CAST(tokens_used AS SIGNED), \
                    CAST(COALESCE(JSON_REMOVE(metadata, '$.images'), JSON_OBJECT()) AS CHAR), \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM conversation_messages WHERE session_id = ? \
             ORDER BY id DESC LIMIT ?",
        )
        .bind(session_id)
        .bind(CONTEXT_MESSAGE_LIMIT)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        let mut messages: Vec<ChatMessage> = rows.iter().map(row_to_message).collect();
        messages.reverse();
        Ok(messages)
    }

    pub async fn delete_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        self.get_chat_session(session_id, user_id, business_id)
            .await?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        let outcome: Result<(), MemoryError> = async {
            sqlx::query("DELETE FROM conversation_messages WHERE session_id = ? AND user_id = ?")
                .bind(session_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| MemoryError::Other(error.to_string()))?;
            sqlx::query("DELETE FROM conversation_summaries WHERE session_id = ? AND user_id = ?")
                .bind(session_id)
                .bind(user_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| MemoryError::Other(error.to_string()))?;
            let result =
                sqlx::query("DELETE FROM chat_sessions WHERE session_id = ? AND user_id = ?")
                    .bind(session_id)
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| MemoryError::Other(error.to_string()))?;
            if result.rows_affected() == 0 {
                return Err(MemoryError::ChatNotFound);
            }
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx
                .commit()
                .await
                .map_err(|error| MemoryError::Other(error.to_string())),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn update_chat_session(
        &self,
        session: &ChatSession,
        title: &str,
        summary: &str,
        metadata: &str,
    ) -> Result<ChatSession, MemoryError> {
        let metadata = if metadata.is_empty() { "{}" } else { metadata };
        let title = if title.is_empty() { None } else { Some(title) };
        let summary = if summary.is_empty() {
            None
        } else {
            Some(summary)
        };
        sqlx::query(
            "UPDATE chat_sessions SET title = ?, summary = ?, metadata = ?, \
             last_activity = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
             WHERE session_id = ? AND user_id = ?",
        )
        .bind(title)
        .bind(summary)
        .bind(metadata)
        .bind(&session.session_id)
        .bind(session.user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        self.get_chat_session_raw(&session.session_id, session.user_id)
            .await?
            .ok_or(MemoryError::ChatNotFound)
    }

    pub async fn list_projects(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<Vec<Project>, MemoryError> {
        let rows = sqlx::query(
            "SELECT id, name, icon, color, context, CAST(updated_at AS DATETIME) AS updated_at FROM caret_projects \
             WHERE user_id = ? AND business_id = ? AND archived = FALSE \
             ORDER BY updated_at DESC, id",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(rows.iter().map(row_to_project).collect())
    }

    pub async fn get_project(
        &self,
        id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Project, MemoryError> {
        let row = sqlx::query(
            "SELECT id, name, icon, color, context, CAST(updated_at AS DATETIME) AS updated_at FROM caret_projects \
             WHERE id = ? AND user_id = ? AND business_id = ? AND archived = FALSE",
        )
        .bind(id)
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?
        .ok_or(MemoryError::ChatNotFound)?;
        Ok(row_to_project(&row))
    }

    pub async fn save_project(
        &self,
        project: &Project,
        user_id: i64,
        business_id: i64,
        create: bool,
    ) -> Result<Project, MemoryError> {
        if create {
            sqlx::query(
                "INSERT INTO caret_projects (id, user_id, business_id, name, icon, color, context) \
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&project.id)
            .bind(user_id)
            .bind(business_id)
            .bind(&project.name)
            .bind(&project.icon)
            .bind(&project.color)
            .bind(&project.context)
            .execute(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        } else {
            self.get_project(&project.id, user_id, business_id).await?;
            sqlx::query(
                "UPDATE caret_projects SET name = ?, icon = ?, color = ?, context = ? \
                 WHERE id = ? AND user_id = ? AND business_id = ? AND archived = FALSE",
            )
            .bind(&project.name)
            .bind(&project.icon)
            .bind(&project.color)
            .bind(&project.context)
            .bind(&project.id)
            .bind(user_id)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        }
        self.get_project(&project.id, user_id, business_id).await
    }

    pub async fn archive_project(
        &self,
        id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        self.get_project(id, user_id, business_id).await?;
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        let outcome: Result<(), MemoryError> = async {
            sqlx::query(
                "UPDATE chat_sessions SET metadata = JSON_REMOVE(metadata, '$.project_id'), \
                 updated_at = CURRENT_TIMESTAMP \
                 WHERE user_id = ? AND CAST(JSON_UNQUOTE(JSON_EXTRACT(metadata,'$.business_id')) AS UNSIGNED) = ? \
                   AND JSON_UNQUOTE(JSON_EXTRACT(metadata,'$.project_id')) = ?",
            )
            .bind(user_id)
            .bind(business_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            sqlx::query(
                "UPDATE caret_projects SET archived = TRUE \
                 WHERE id = ? AND user_id = ? AND business_id = ? AND archived = FALSE",
            )
            .bind(id)
            .bind(user_id)
            .bind(business_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            Ok(())
        }
        .await;
        match outcome {
            Ok(()) => tx
                .commit()
                .await
                .map_err(|error| MemoryError::Other(error.to_string())),
            Err(error) => {
                let _ = tx.rollback().await;
                Err(error)
            }
        }
    }

    pub async fn set_chat_project(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
        project_id: &str,
    ) -> Result<(), MemoryError> {
        self.get_chat_session(session_id, user_id, business_id)
            .await?;
        if !project_id.is_empty() {
            self.get_project(project_id, user_id, business_id).await?;
        }
        sqlx::query(
            "UPDATE chat_sessions SET metadata = JSON_SET(COALESCE(metadata, JSON_OBJECT()), \
             '$.project_id', ?), updated_at = CURRENT_TIMESTAMP \
             WHERE session_id = ? AND user_id = ?",
        )
        .bind(project_id)
        .bind(session_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(())
    }

    async fn visible_memory(
        &self,
        id: i64,
        user_id: i64,
        legacy_business: i64,
        business_id: i64,
    ) -> Result<Option<UserMemory>, MemoryError> {
        let row = sqlx::query(
            "SELECT m.id, m.user_id, m.memory_type, m.`key`, m.value, m.confidence, \
                    m.source_session, CAST(m.created_at AS DATETIME) AS created_at, CAST(m.updated_at AS DATETIME) AS updated_at \
             FROM user_memory m WHERE m.id = ? AND m.user_id = ? AND m.confidence > 0.7 AND ( \
                 m.memory_type IN ('preference','interest','lesson') OR EXISTS ( \
                     SELECT 1 FROM chat_sessions source_chat \
                     WHERE source_chat.session_id = m.source_session AND source_chat.user_id = ? \
                       AND COALESCE(CAST(JSON_UNQUOTE(JSON_EXTRACT(source_chat.metadata,'$.business_id')) AS UNSIGNED), ?) = ?))",
        )
        .bind(id)
        .bind(user_id)
        .bind(user_id)
        .bind(legacy_business)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(row.as_ref().map(row_to_memory))
    }

    pub async fn list_memories(
        &self,
        user_id: i64,
        business_id: i64,
    ) -> Result<Vec<UserMemory>, MemoryError> {
        let legacy_business = self.default_business(user_id).await?;
        let rows = sqlx::query(
            "SELECT m.id, m.user_id, m.memory_type, m.`key`, m.value, m.confidence, \
                    m.source_session, CAST(m.created_at AS DATETIME) AS created_at, CAST(m.updated_at AS DATETIME) AS updated_at \
             FROM user_memory m WHERE m.user_id = ? AND m.confidence > 0.7 AND ( \
                 m.memory_type IN ('preference','interest','lesson') OR EXISTS ( \
                     SELECT 1 FROM chat_sessions source_chat \
                     WHERE source_chat.session_id = m.source_session AND source_chat.user_id = ? \
                       AND COALESCE(CAST(JSON_UNQUOTE(JSON_EXTRACT(source_chat.metadata,'$.business_id')) AS UNSIGNED), ?) = ?)) \
             ORDER BY m.updated_at DESC, m.id DESC LIMIT 200",
        )
        .bind(user_id)
        .bind(user_id)
        .bind(legacy_business)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(rows.iter().map(row_to_memory).collect())
    }

    pub async fn save_memory(
        &self,
        id: i64,
        value: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<UserMemory, MemoryError> {
        let legacy_business = self.default_business(user_id).await?;
        let target_id = if id == 0 {
            let key = format!("note_{}", uuid::Uuid::new_v4());
            let result = sqlx::query(
                "INSERT INTO user_memory (user_id, memory_type, `key`, value, confidence) \
                 VALUES (?, 'preference', ?, ?, 1)",
            )
            .bind(user_id)
            .bind(key)
            .bind(value)
            .execute(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            result.last_insert_id() as i64
        } else {
            let result = sqlx::query(
                "UPDATE user_memory m SET m.value = ?, m.updated_at = CURRENT_TIMESTAMP \
                 WHERE m.id = ? AND m.user_id = ? AND m.confidence > 0.7 AND ( \
                     m.memory_type IN ('preference','interest','lesson') OR EXISTS ( \
                         SELECT 1 FROM chat_sessions source_chat \
                         WHERE source_chat.session_id = m.source_session AND source_chat.user_id = ? \
                           AND COALESCE(CAST(JSON_UNQUOTE(JSON_EXTRACT(source_chat.metadata,'$.business_id')) AS UNSIGNED), ?) = ?))",
            )
            .bind(value)
            .bind(id)
            .bind(user_id)
            .bind(user_id)
            .bind(legacy_business)
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
            if result.rows_affected() == 0
                && self
                    .visible_memory(id, user_id, legacy_business, business_id)
                    .await?
                    .is_none()
            {
                return Err(MemoryError::MemoryNotFound);
            }
            id
        };
        self.visible_memory(target_id, user_id, legacy_business, business_id)
            .await?
            .ok_or(MemoryError::MemoryNotFound)
    }

    pub async fn delete_memory(
        &self,
        id: i64,
        user_id: i64,
        business_id: i64,
    ) -> Result<(), MemoryError> {
        let legacy_business = self.default_business(user_id).await?;
        if self
            .visible_memory(id, user_id, legacy_business, business_id)
            .await?
            .is_none()
        {
            return Err(MemoryError::MemoryNotFound);
        }
        sqlx::query("DELETE FROM user_memory WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .execute(&self.pool)
            .await
            .map_err(|error| MemoryError::Other(error.to_string()))?;
        Ok(())
    }
}

#[allow(dead_code)]
fn unused(_: NaiveDateTime, _: &mut Transaction<'_, MySql>) {}
