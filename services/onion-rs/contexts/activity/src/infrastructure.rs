use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::ActivityRepository;
use crate::domain::{ActivityLog, ActivityPage};

#[async_trait]
pub trait ActorNameReader: Send + Sync {
    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String>;
}

#[derive(Clone)]
pub struct SqlxActivityRepository {
    pool: MySqlPool,
    actor_names: Option<Arc<dyn ActorNameReader>>,
}

impl SqlxActivityRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            pool,
            actor_names: None,
        }
    }

    pub fn with_actor_names(mut self, reader: Arc<dyn ActorNameReader>) -> Self {
        self.actor_names = Some(reader);
        self
    }
}

#[async_trait]
impl ActivityRepository for SqlxActivityRepository {
    async fn list_activity(
        &self,
        business_id: i64,
        app: &str,
        limit: i32,
        offset: i32,
    ) -> Result<ActivityPage, String> {
        let mut limit = limit;
        if limit <= 0 {
            limit = 50;
        }
        if limit > 200 {
            limit = 200;
        }
        let mut offset = offset;
        if offset < 0 {
            offset = 0;
        }

        let rows = sqlx::query(
            "SELECT a.id, a.owner_id, a.business_id, a.app, a.entity_type, a.entity_id, \
                    a.action, a.description, a.user_id, CAST(a.created_at AS DATETIME) AS created_at \
             FROM activity_log a \
             WHERE a.business_id = ? AND (? = '' OR a.app = ?) \
             ORDER BY a.created_at DESC \
             LIMIT ? OFFSET ?",
        )
        .bind(business_id)
        .bind(app)
        .bind(app)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| {
            eprintln!("Failed to list activity: {error}");
            error.to_string()
        })?;

        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let mut entry = ActivityLog {
                id: row.try_get(0).map_err(|e| e.to_string())?,
                owner_id: row.try_get(1).map_err(|e| e.to_string())?,
                business_id: row.try_get(2).map_err(|e| e.to_string())?,
                app: row.try_get(3).map_err(|e| e.to_string())?,
                entity_type: row.try_get(4).map_err(|e| e.to_string())?,
                entity_id: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                action: row.try_get(6).map_err(|e| e.to_string())?,
                description: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                user_id: row
                    .try_get::<Option<i64>, _>(8)
                    .map_err(|e| e.to_string())?
                    .unwrap_or(0),
                user_name: String::new(),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(9)
                    .map_err(|e| e.to_string())?,
            };
            if entry.user_id > 0 {
                if let Some(reader) = &self.actor_names {
                    match reader.business_user_name(business_id, entry.user_id).await {
                        Ok(name) => entry.user_name = name,
                        Err(error) => {
                            eprintln!(
                                "Failed to resolve activity actor name user_id={}: {error}",
                                entry.user_id
                            );
                        }
                    }
                }
            }
            entries.push(entry);
        }

        let total = sqlx::query(
            "SELECT COUNT(*) AS total FROM activity_log a \
             WHERE a.business_id = ? AND (? = '' OR a.app = ?)",
        )
        .bind(business_id)
        .bind(app)
        .bind(app)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| {
            eprintln!("Failed to count activity: {error}");
            error.to_string()
        })?
        .try_get::<i64, _>(0)
        .map_err(|e| e.to_string())?;

        Ok(ActivityPage { entries, total })
    }
}

#[derive(serde::Deserialize)]
struct MutationPayload {
    #[serde(default)]
    app: String,
    #[serde(default)]
    actor_id: i64,
    #[serde(default)]
    action: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    old_values: Option<serde_json::Value>,
    #[serde(default)]
    new_values: Option<serde_json::Value>,
    #[serde(default)]
    ip_address: String,
}

fn audit_app_allowed(app: &str) -> bool {
    matches!(app, "erp" | "pos" | "hub" | "flow")
}

fn nullable_json(value: Option<serde_json::Value>) -> Option<String> {
    match value {
        None | Some(serde_json::Value::Null) => None,
        Some(value) => Some(value.to_string()),
    }
}

/// Commits the Activity projection of an `entity_mutated` fact. Event identity
/// makes retries idempotent through `activity_log.source_event_id`.
pub async fn record_fact(
    pool: &MySqlPool,
    event: &onion_platform::eventbus::Event,
) -> Result<(), String> {
    if event.event_type != "entity_mutated" {
        return Ok(());
    }
    let source_event_id = i64::try_from(event.id)
        .ok()
        .filter(|id| *id != 0)
        .ok_or_else(|| "invalid mutation fact identity".to_string())?;
    if event.business_id <= 0 || event.subject_id <= 0 {
        return Err("invalid mutation fact identity".to_string());
    }
    let payload: MutationPayload =
        serde_json::from_str(&event.payload).map_err(|error| error.to_string())?;
    if !audit_app_allowed(&payload.app) || payload.action.is_empty() {
        return Err("invalid mutation fact payload".to_string());
    }
    let occurred_at = if event.occurred_at == NaiveDateTime::default() {
        chrono::Utc::now().naive_utc()
    } else {
        event.occurred_at
    };
    let description = (!payload.description.is_empty()).then_some(payload.description);
    let user_id = (payload.actor_id > 0).then_some(payload.actor_id);
    let ip_address = (!payload.ip_address.is_empty()).then_some(payload.ip_address);
    sqlx::query(
        "INSERT INTO activity_log \
           (owner_id, business_id, app, entity_type, entity_id, action, description, \
            user_id, old_values, new_values, ip_address, created_at, source_event_id) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(event.business_id)
    .bind(event.business_id)
    .bind(&payload.app)
    .bind(&event.subject_type)
    .bind(event.subject_id)
    .bind(&payload.action)
    .bind(description)
    .bind(user_id)
    .bind(nullable_json(payload.old_values))
    .bind(nullable_json(payload.new_values))
    .bind(ip_address)
    .bind(occurred_at)
    .bind(source_event_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub struct ActivitySubscriber {
    pool: MySqlPool,
}

impl ActivitySubscriber {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl onion_platform::eventbus::EventSubscriber for ActivitySubscriber {
    async fn dispatch_event(&self, event: &onion_platform::eventbus::Event) -> Result<(), String> {
        record_fact(&self.pool, event).await
    }
}
