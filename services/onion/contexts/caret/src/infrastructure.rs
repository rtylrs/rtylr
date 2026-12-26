use async_trait::async_trait;
use chrono::NaiveDateTime;
use serde_json::Value;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::CaretRepository;
use crate::domain::{
    BuddyAction, BuddyRoutine, BuddyRun, BuddySettings, ChatSession, ConversationMessage,
    ReplyFeedback,
};

pub const ROUTINE_NOT_FOUND: &str = "routine not found";
pub const ACTION_STATE_CHANGED: &str = "action state changed before completion";

#[derive(Clone)]
pub struct SqlxCaretRepository {
    pool: MySqlPool,
}

impl SqlxCaretRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn enqueue_due(&self, limit: i64) -> Result<usize, String> {
        enqueue_due(&self.pool, limit).await
    }
}

pub async fn enqueue_due(pool: &MySqlPool, limit: i64) -> Result<usize, String> {
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let due = sqlx::query_as::<_, (i64, i64)>(
        "SELECT CAST(id AS SIGNED), CAST(buddy_id AS SIGNED) FROM caret_buddy_routines \
         WHERE enabled = 1 AND next_run_at IS NOT NULL AND next_run_at <= NOW() \
         ORDER BY next_run_at LIMIT ? FOR UPDATE",
    )
    .bind(limit.max(0))
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| format!("list due routines: {error}"))?;
    let mut queued = 0usize;
    for (routine_id, buddy_id) in due {
        let (buddy_row_id, business_id, daily_run_cap) = sqlx::query_as::<_, (i64, i64, i64)>(
            "SELECT CAST(id AS SIGNED), CAST(business_id AS SIGNED), \
                        CAST(daily_run_cap AS SIGNED) \
                 FROM caret_buddies WHERE id = ? LIMIT 1",
        )
        .bind(buddy_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("load buddy: {error}"))?;
        let runs = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM caret_buddy_runs \
             WHERE buddy_id = ? AND created_at >= DATE_SUB(NOW(), INTERVAL 24 HOUR)",
        )
        .bind(buddy_row_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("count runs: {error}"))?;
        if runs < daily_run_cap {
            sqlx::query(
                "INSERT INTO caret_buddy_runs (buddy_id, business_id, routine_id, trigger_kind) \
                 VALUES (?, ?, ?, 'routine')",
            )
            .bind(buddy_row_id)
            .bind(business_id)
            .bind(routine_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("insert run: {error}"))?;
            queued += 1;
        }
        sqlx::query(
            "UPDATE caret_buddy_routines \
             SET last_run_at = NOW(), \
                 next_run_at = DATE_ADD( \
                   next_run_at, \
                   INTERVAL (FLOOR(TIMESTAMPDIFF(MINUTE, next_run_at, NOW()) / every_minutes) + 1) * every_minutes MINUTE \
                 ) \
             WHERE id = ?",
        )
        .bind(routine_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("advance routine: {error}"))?;
    }
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(queued)
}

fn parse_json(raw: Option<String>) -> Option<Value> {
    raw.and_then(|text| serde_json::from_str(&text).ok())
}

fn parse_input(raw: Option<String>) -> Value {
    raw.and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null)
}

fn row_to_buddy_action(row: &sqlx::mysql::MySqlRow) -> Result<BuddyAction, String> {
    Ok(BuddyAction {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        run_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        tool_name: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
        input: parse_input(
            row.try_get::<Option<String>, _>(3)
                .map_err(|e| e.to_string())?,
        ),
        status: row.try_get::<String, _>(4).map_err(|e| e.to_string())?,
        decided_by: row.try_get::<i64, _>(5).map_err(|e| e.to_string())?,
        result: parse_json(
            row.try_get::<Option<String>, _>(6)
                .map_err(|e| e.to_string())?,
        ),
        expires_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| e.to_string())?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| e.to_string())?,
        decided_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| e.to_string())?,
    })
}

fn row_to_routine(row: &sqlx::mysql::MySqlRow) -> Result<BuddyRoutine, String> {
    Ok(BuddyRoutine {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        buddy_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        user_id: row.try_get::<i64, _>(3).map_err(|e| e.to_string())?,
        name: row.try_get::<String, _>(4).map_err(|e| e.to_string())?,
        instructions: row.try_get::<String, _>(5).map_err(|e| e.to_string())?,
        every_minutes: row.try_get::<i64, _>(6).map_err(|e| e.to_string())?,
        enabled: row.try_get::<i64, _>(7).map_err(|e| e.to_string())? != 0,
        next_run_at: row
            .try_get::<Option<NaiveDateTime>, _>(8)
            .map_err(|e| e.to_string())?,
        last_run_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| e.to_string())?,
    })
}

fn row_to_message(row: &sqlx::mysql::MySqlRow) -> Result<ConversationMessage, String> {
    Ok(ConversationMessage {
        id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
        session_id: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
        user_id: row.try_get::<i64, _>(2).map_err(|e| e.to_string())?,
        role: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        content: row.try_get::<String, _>(4).map_err(|e| e.to_string())?,
        tokens_used: row
            .try_get::<Option<i64>, _>(5)
            .map_err(|e| e.to_string())?
            .unwrap_or(0) as i32,
        metadata: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| e.to_string())?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(7)
            .map_err(|e| e.to_string())?,
    })
}

#[async_trait]
impl CaretRepository for SqlxCaretRepository {
    async fn buddy_settings(&self, business_id: i64) -> Result<Option<BuddySettings>, String> {
        let row = sqlx::query(
            "SELECT CAST(business_id AS SIGNED), CAST(run_as_user_id AS SIGNED), \
                    CAST(enabled AS SIGNED), instructions, CAST(interval_minutes AS SIGNED), \
                    CAST(daily_run_cap AS SIGNED) \
             FROM caret_buddies WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(BuddySettings {
            business_id: row.try_get(0).map_err(|e| e.to_string())?,
            run_as_user_id: row.try_get(1).map_err(|e| e.to_string())?,
            enabled: row.try_get::<i64, _>(2).map_err(|e| e.to_string())? != 0,
            instructions: row.try_get(3).map_err(|e| e.to_string())?,
            interval_minutes: row.try_get(4).map_err(|e| e.to_string())?,
            daily_run_cap: row.try_get(5).map_err(|e| e.to_string())?,
        }))
    }

    async fn save_buddy_settings(&self, settings: &BuddySettings) -> Result<(), String> {
        let enabled_flag = if settings.enabled { 1_i64 } else { 0 };
        sqlx::query(
            "INSERT INTO caret_buddies (business_id, run_as_user_id, enabled, instructions, \
                    interval_minutes, daily_run_cap, next_run_at) \
             VALUES (?, ?, ?, ?, ?, ?, CASE WHEN ? = 1 THEN NOW() ELSE NULL END) \
             ON DUPLICATE KEY UPDATE \
               run_as_user_id = VALUES(run_as_user_id), \
               enabled = VALUES(enabled), \
               instructions = VALUES(instructions), \
               interval_minutes = VALUES(interval_minutes), \
               daily_run_cap = VALUES(daily_run_cap), \
               next_run_at = CASE \
                 WHEN VALUES(enabled) = 0 THEN NULL \
                 WHEN next_run_at IS NULL THEN NOW() \
                 ELSE next_run_at \
               END",
        )
        .bind(settings.business_id)
        .bind(settings.run_as_user_id)
        .bind(enabled_flag)
        .bind(&settings.instructions)
        .bind(settings.interval_minutes)
        .bind(settings.daily_run_cap)
        .bind(enabled_flag)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn buddy_runs(&self, business_id: i64) -> Result<Vec<BuddyRun>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), trigger_kind, status, COALESCE(report, ''), \
                    COALESCE(error, ''), CAST(tool_calls AS SIGNED), CAST(tokens AS SIGNED), \
                    CAST(created_at AS DATETIME) AS created_at, CAST(started_at AS DATETIME) AS started_at, CAST(finished_at AS DATETIME) AS finished_at \
             FROM caret_buddy_runs WHERE business_id = ? ORDER BY id DESC LIMIT 100",
        )
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        rows.iter()
            .map(|row| {
                Ok(BuddyRun {
                    id: row.try_get(0).map_err(|e| e.to_string())?,
                    trigger_kind: row.try_get(1).map_err(|e| e.to_string())?,
                    status: row.try_get(2).map_err(|e| e.to_string())?,
                    report: row.try_get(3).map_err(|e| e.to_string())?,
                    error: row.try_get(4).map_err(|e| e.to_string())?,
                    tool_calls: row.try_get::<i64, _>(5).map_err(|e| e.to_string())? as i32,
                    tokens: row.try_get(6).map_err(|e| e.to_string())?,
                    created_at: row
                        .try_get::<Option<NaiveDateTime>, _>(7)
                        .map_err(|e| e.to_string())?,
                    started_at: row
                        .try_get::<Option<NaiveDateTime>, _>(8)
                        .map_err(|e| e.to_string())?,
                    finished_at: row
                        .try_get::<Option<NaiveDateTime>, _>(9)
                        .map_err(|e| e.to_string())?,
                })
            })
            .collect()
    }

    async fn buddy_actions(
        &self,
        business_id: i64,
        status: &str,
    ) -> Result<Vec<BuddyAction>, String> {
        let rows = if status.is_empty() {
            sqlx::query(
                "SELECT CAST(id AS SIGNED), CAST(run_id AS SIGNED), tool_name, \
                        CAST(input AS CHAR), status, CAST(COALESCE(decided_by, 0) AS SIGNED), \
                        CAST(result AS CHAR), CAST(expires_at AS DATETIME) AS expires_at, CAST(created_at AS DATETIME) AS created_at, CAST(decided_at AS DATETIME) AS decided_at \
                 FROM caret_buddy_actions WHERE business_id = ? ORDER BY id DESC LIMIT 100",
            )
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?
        } else {
            sqlx::query(
                "SELECT CAST(id AS SIGNED), CAST(run_id AS SIGNED), tool_name, \
                        CAST(input AS CHAR), status, CAST(COALESCE(decided_by, 0) AS SIGNED), \
                        CAST(result AS CHAR), CAST(expires_at AS DATETIME) AS expires_at, CAST(created_at AS DATETIME) AS created_at, CAST(decided_at AS DATETIME) AS decided_at \
                 FROM caret_buddy_actions WHERE business_id = ? AND status = ? \
                 ORDER BY id DESC LIMIT 100",
            )
            .bind(business_id)
            .bind(status)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?
        };
        rows.iter().map(row_to_buddy_action).collect()
    }

    async fn buddy_action(&self, business_id: i64, id: i64) -> Result<Option<BuddyAction>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(run_id AS SIGNED), tool_name, \
                    CAST(input AS CHAR), status, CAST(COALESCE(decided_by, 0) AS SIGNED), \
                    CAST(result AS CHAR), CAST(expires_at AS DATETIME) AS expires_at, CAST(created_at AS DATETIME) AS created_at, CAST(decided_at AS DATETIME) AS decided_at \
             FROM caret_buddy_actions WHERE id = ? AND business_id = ? LIMIT 1",
        )
        .bind(id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        row.as_ref().map(row_to_buddy_action).transpose()
    }

    async fn claim_buddy_action(
        &self,
        business_id: i64,
        id: i64,
        user_id: i64,
        status: &str,
    ) -> Result<bool, String> {
        let result = sqlx::query(
            "UPDATE caret_buddy_actions SET status = ?, decided_by = ?, decided_at = NOW() \
             WHERE id = ? AND business_id = ? AND status = 'pending' AND expires_at > NOW()",
        )
        .bind(status)
        .bind(user_id)
        .bind(id)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.rows_affected() == 1)
    }

    async fn finish_buddy_action(
        &self,
        business_id: i64,
        id: i64,
        user_id: i64,
        status: &str,
        result: &Value,
    ) -> Result<(), String> {
        let encoded = serde_json::to_string(result).map_err(|error| error.to_string())?;
        let affected = sqlx::query(
            "UPDATE caret_buddy_actions SET status = ?, result = ? \
             WHERE id = ? AND business_id = ? AND status = 'approved' AND decided_by = ?",
        )
        .bind(status)
        .bind(encoded)
        .bind(id)
        .bind(business_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected();
        if affected != 1 {
            return Err(ACTION_STATE_CHANGED.into());
        }
        Ok(())
    }

    async fn buddy_routines(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Vec<BuddyRoutine>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(buddy_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(user_id AS SIGNED), name, instructions, CAST(every_minutes AS SIGNED), \
                    CAST(enabled AS SIGNED), CAST(next_run_at AS DATETIME) AS next_run_at, CAST(last_run_at AS DATETIME) AS last_run_at \
             FROM caret_buddy_routines WHERE business_id = ? AND user_id = ? ORDER BY id",
        )
        .bind(business_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        rows.iter().map(row_to_routine).collect()
    }

    async fn create_buddy_routine(&self, routine: &BuddyRoutine) -> Result<BuddyRoutine, String> {
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query(
            "INSERT IGNORE INTO caret_buddies (business_id, run_as_user_id, enabled, instructions) \
             VALUES (?, ?, 0, '')",
        )
        .bind(routine.business_id)
        .bind(routine.user_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("ensure buddy: {error}"))?;
        let buddy_id = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(id AS SIGNED) FROM caret_buddies WHERE business_id = ? LIMIT 1",
        )
        .bind(routine.business_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("load buddy: {error}"))?;
        let inserted = sqlx::query(
            "INSERT INTO caret_buddy_routines \
                    (buddy_id, business_id, user_id, name, instructions, every_minutes, enabled, next_run_at) \
             VALUES (?, ?, ?, ?, ?, ?, 1, ?)",
        )
        .bind(buddy_id)
        .bind(routine.business_id)
        .bind(routine.user_id)
        .bind(&routine.name)
        .bind(&routine.instructions)
        .bind(routine.every_minutes)
        .bind(routine.next_run_at)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("insert routine: {error}"))?;
        let id = inserted.last_insert_id() as i64;
        tx.commit().await.map_err(|error| error.to_string())?;
        self.buddy_routine(routine.business_id, routine.user_id, id)
            .await?
            .ok_or_else(|| "routine not found after insert".to_string())
    }

    async fn buddy_routine(
        &self,
        business_id: i64,
        user_id: i64,
        id: i64,
    ) -> Result<Option<BuddyRoutine>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(buddy_id AS SIGNED), CAST(business_id AS SIGNED), \
                    CAST(user_id AS SIGNED), name, instructions, CAST(every_minutes AS SIGNED), \
                    CAST(enabled AS SIGNED), CAST(next_run_at AS DATETIME) AS next_run_at, CAST(last_run_at AS DATETIME) AS last_run_at \
             FROM caret_buddy_routines WHERE id = ? AND business_id = ? AND user_id = ? LIMIT 1",
        )
        .bind(id)
        .bind(business_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        row.as_ref().map(row_to_routine).transpose()
    }

    async fn update_buddy_routine(&self, routine: &BuddyRoutine) -> Result<(), String> {
        let affected = sqlx::query(
            "UPDATE caret_buddy_routines SET name = ?, instructions = ?, every_minutes = ?, \
                    enabled = ?, next_run_at = ? \
             WHERE id = ? AND business_id = ? AND user_id = ?",
        )
        .bind(&routine.name)
        .bind(&routine.instructions)
        .bind(routine.every_minutes)
        .bind(if routine.enabled { 1_i64 } else { 0 })
        .bind(routine.next_run_at)
        .bind(routine.id)
        .bind(routine.business_id)
        .bind(routine.user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected();
        if affected == 0
            && self
                .buddy_routine(routine.business_id, routine.user_id, routine.id)
                .await?
                .is_none()
        {
            return Err(ROUTINE_NOT_FOUND.into());
        }
        Ok(())
    }

    async fn delete_buddy_routine(
        &self,
        business_id: i64,
        user_id: i64,
        id: i64,
    ) -> Result<(), String> {
        let affected = sqlx::query(
            "DELETE FROM caret_buddy_routines WHERE id = ? AND business_id = ? AND user_id = ?",
        )
        .bind(id)
        .bind(business_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?
        .rows_affected();
        if affected == 0 {
            return Err(ROUTINE_NOT_FOUND.into());
        }
        Ok(())
    }

    async fn get_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Option<ChatSession>, String> {
        let row = sqlx::query(
            "SELECT CAST(id AS SIGNED), CAST(user_id AS SIGNED), session_id, \
                    COALESCE(title, ''), COALESCE(summary, ''), \
                    COALESCE(CAST(metadata AS CHAR), '') \
             FROM chat_sessions WHERE session_id = ? AND user_id = ? LIMIT 1",
        )
        .bind(session_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let session = ChatSession {
            id: row.try_get(0).map_err(|e| e.to_string())?,
            user_id: row.try_get(1).map_err(|e| e.to_string())?,
            session_id: row.try_get(2).map_err(|e| e.to_string())?,
            title: row.try_get(3).map_err(|e| e.to_string())?,
            summary: row.try_get(4).map_err(|e| e.to_string())?,
            metadata: row.try_get(5).map_err(|e| e.to_string())?,
        };
        if business_id > 0 {
            let metadata: Value = match serde_json::from_str(&session.metadata) {
                Ok(value) => value,
                Err(_) => return Ok(None),
            };
            let stored_business = match metadata {
                Value::Null => 0,
                Value::Object(mut object) => match object.remove("business_id") {
                    None | Some(Value::Null) => 0,
                    Some(Value::Number(number)) => match number.as_i64() {
                        Some(value) => value,
                        None => return Ok(None),
                    },
                    Some(_) => return Ok(None),
                },
                _ => return Ok(None),
            };
            if stored_business == 0 {
                let legacy = sqlx::query_scalar::<_, i64>(
                    "SELECT CAST(COALESCE(business_id, 0) AS SIGNED) FROM users WHERE id = ? LIMIT 1",
                )
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| error.to_string())?
                .unwrap_or(0);
                if legacy != business_id {
                    return Ok(None);
                }
            } else if stored_business != business_id {
                return Ok(None);
            }
        }
        Ok(Some(session))
    }

    async fn create_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        title: &str,
        metadata: &str,
        business_id: i64,
    ) -> Result<Option<ChatSession>, String> {
        let title = if title.is_empty() { None } else { Some(title) };
        sqlx::query(
            "INSERT INTO chat_sessions (user_id, session_id, title, metadata) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(user_id)
        .bind(session_id)
        .bind(title)
        .bind(metadata)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        self.get_chat_session(session_id, user_id, business_id)
            .await
    }

    async fn latest_assistant_at(&self, session_id: &str) -> Result<Option<NaiveDateTime>, String> {
        let row = sqlx::query(
            "SELECT CAST(created_at AS DATETIME) AS created_at FROM conversation_messages \
             WHERE session_id = ? AND role = 'assistant' ORDER BY id DESC LIMIT 1",
        )
        .bind(session_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        row.try_get::<Option<NaiveDateTime>, _>(0)
            .map_err(|error| error.to_string())
    }

    async fn session_messages(&self, session_id: &str) -> Result<Vec<ConversationMessage>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), session_id, CAST(user_id AS SIGNED), role, content, \
                    COALESCE(tokens_used, 0), COALESCE(CAST(metadata AS CHAR), ''), CAST(created_at AS DATETIME) AS created_at \
             FROM conversation_messages WHERE session_id = ? \
             AND role IN ('user','assistant') AND JSON_SEARCH(metadata,'one','tool_call',NULL,'$.blocks[*].type') IS NULL \
             ORDER BY conversation_messages.created_at ASC",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        rows.iter().map(row_to_message).collect()
    }

    async fn context_messages(&self, session_id: &str) -> Result<Vec<ConversationMessage>, String> {
        let rows = sqlx::query(
            "SELECT CAST(id AS SIGNED), session_id, CAST(user_id AS SIGNED), role, content, \
                    COALESCE(tokens_used, 0), \
                    CAST(COALESCE(JSON_REMOVE(metadata, '$.images'), JSON_OBJECT()) AS CHAR), \
                    CAST(created_at AS DATETIME) AS created_at \
             FROM conversation_messages WHERE session_id = ? \
             AND role IN ('user','assistant') AND JSON_SEARCH(metadata,'one','tool_call',NULL,'$.blocks[*].type') IS NULL \
             ORDER BY id DESC LIMIT 400",
        )
        .bind(session_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut messages = rows
            .iter()
            .map(row_to_message)
            .collect::<Result<Vec<_>, _>>()?;
        messages.reverse();
        Ok(messages)
    }

    async fn create_message(
        &self,
        session_id: &str,
        user_id: i64,
        role: &str,
        content: &str,
        tokens_used: i32,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO conversation_messages \
                    (session_id, user_id, role, content, tokens_used, metadata) \
             VALUES (?, ?, ?, ?, ?, '{}')",
        )
        .bind(session_id)
        .bind(user_id)
        .bind(role)
        .bind(content)
        .bind(tokens_used)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn save_chat_message(
        &self,
        session_id: &str,
        user_id: i64,
        role: &str,
        content: &str,
        tokens_used: i32,
        metadata: &Value,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO conversation_messages \
                    (session_id, user_id, role, content, tokens_used, metadata) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(session_id)
        .bind(user_id)
        .bind(role)
        .bind(content)
        .bind(tokens_used)
        .bind(metadata.to_string())
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        sqlx::query(
            "UPDATE chat_sessions SET last_activity = CURRENT_TIMESTAMP, \
                    updated_at = CURRENT_TIMESTAMP WHERE session_id = ? AND user_id = ?",
        )
        .bind(session_id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(result.last_insert_id() as i64)
    }

    async fn project_context(
        &self,
        project_id: &str,
        user_id: i64,
        business_id: i64,
    ) -> Result<Option<String>, String> {
        sqlx::query_scalar::<_, String>(
            "SELECT COALESCE(context, '') FROM caret_projects \
             WHERE id = ? AND user_id = ? AND business_id = ? AND archived = FALSE",
        )
        .bind(project_id)
        .bind(user_id)
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    /// Notes about one business stay with chats in that business.
    async fn saved_memories(&self, user_id: i64, business_id: i64) -> Result<Vec<String>, String> {
        sqlx::query_scalar::<_, String>(
            "SELECT m.value FROM user_memory m WHERE m.user_id = ? AND m.confidence > 0.7 AND ( \
                 m.memory_type IN ('preference','interest','lesson') OR EXISTS ( \
                     SELECT 1 FROM chat_sessions c \
                     WHERE c.session_id = m.source_session AND c.user_id = m.user_id \
                       AND CAST(JSON_UNQUOTE(JSON_EXTRACT(c.metadata,'$.business_id')) AS UNSIGNED) = ?)) \
             ORDER BY m.updated_at DESC, m.id DESC LIMIT 40",
        )
        .bind(user_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())
    }

    async fn save_reply_feedback(
        &self,
        user_id: i64,
        feedback: &ReplyFeedback,
    ) -> Result<(), String> {
        if matches!(feedback.rating.as_str(), "up" | "down" | "clear") {
            sqlx::query(
                "DELETE FROM caret_reply_feedback WHERE user_id = ? AND message_id = ? \
                 AND rating IN ('up','down') AND rating <> ?",
            )
            .bind(user_id)
            .bind(feedback.message_id)
            .bind(&feedback.rating)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
            if feedback.rating == "clear" {
                return Ok(());
            }
        }
        sqlx::query(
            "INSERT INTO caret_reply_feedback \
                    (user_id, session_id, message_id, rating, reason, prompt_excerpt, reply_excerpt) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE reason = VALUES(reason), \
               prompt_excerpt = VALUES(prompt_excerpt), reply_excerpt = VALUES(reply_excerpt), \
               distilled_at = NULL",
        )
        .bind(user_id)
        .bind(&feedback.session_id)
        .bind(feedback.message_id)
        .bind(&feedback.rating)
        .bind(&feedback.reason)
        .bind(&feedback.prompt)
        .bind(&feedback.reply)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    async fn pending_reply_feedback_count(&self, user_id: i64) -> Result<i64, String> {
        let count = sqlx::query_scalar::<_, i64>(
            "SELECT CAST(COUNT(*) AS SIGNED) FROM caret_reply_feedback \
             WHERE user_id = ? AND distilled_at IS NULL",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(count.min(20))
    }

    async fn enqueue_due(&self, limit: i64) -> Result<usize, String> {
        enqueue_due(&self.pool, limit).await
    }
}
