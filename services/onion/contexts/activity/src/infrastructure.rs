use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::{MySql, QueryBuilder, Row};

use crate::application::ActivityRepository;
use crate::domain::{ActivityLog, ActivityPage};

#[async_trait]
pub trait ActorNameReader: Send + Sync {
    async fn business_user_name(&self, business_id: i64, user_id: i64) -> Result<String, String>;
}

#[derive(Clone)]
pub struct SqlxActivityRepository {
    pool: MySqlPool,
}

impl SqlxActivityRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    async fn actor_names(
        &self,
        business_id: i64,
        user_ids: HashSet<i64>,
    ) -> sqlx::Result<HashMap<i64, String>> {
        actor_names(&self.pool, business_id, user_ids).await
    }
}

/// Names of the given users, for those who own or belong to the business.
async fn actor_names(
    pool: &MySqlPool,
    business_id: i64,
    user_ids: HashSet<i64>,
) -> sqlx::Result<HashMap<i64, String>> {
    if user_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "SELECT u.id, COALESCE(u.full_name, '') FROM users u \
             JOIN businesses b ON b.id = ",
    );
    query.push_bind(business_id).push(
        " WHERE (b.owner_id = u.id OR EXISTS ( \
                 SELECT 1 FROM authorization_business_members m \
                 WHERE m.business_id = b.id AND m.user_id = u.id \
               )) AND u.id IN (",
    );
    let mut ids = query.separated(", ");
    for user_id in user_ids {
        ids.push_bind(user_id);
    }
    query.push(")");
    Ok(query
        .build_query_as::<(i64, String)>()
        .fetch_all(pool)
        .await?
        .into_iter()
        .collect())
}

/// One recorded change to an entity.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityEvent {
    pub action: String,
    /// `status` in the change's new values, when it has one.
    pub status: Option<String>,
    pub user_id: i64,
    /// Set while the user owns or belongs to the business.
    pub user_name: Option<String>,
    pub created_at: NaiveDateTime,
}

/// The latest `limit` recorded changes to one entity of a business, oldest first. Names
/// follow the activity page: anyone who owns or ever belonged to the business, so a
/// revoked member is still named for what they did.
pub async fn entity_history(
    pool: &MySqlPool,
    business_id: i64,
    app: &str,
    entity_type: &str,
    entity_id: i64,
    limit: i64,
) -> sqlx::Result<Vec<EntityEvent>> {
    let rows = sqlx::query_as::<_, (String, Option<String>, Option<i64>, Option<NaiveDateTime>)>(
        "SELECT action, CAST(JSON_UNQUOTE(JSON_EXTRACT(new_values, '$.status')) AS CHAR(64)), user_id, \
                CAST(created_at AS DATETIME) \
         FROM activity_log \
         WHERE business_id = ? AND entity_type = ? AND entity_id = ? AND app = ? \
         ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .bind(business_id)
    .bind(entity_type)
    .bind(entity_id)
    .bind(app)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    let mut rows = rows;
    rows.reverse();
    let users = rows
        .iter()
        .filter_map(|row| row.2)
        .filter(|id| *id > 0)
        .collect();
    let names = actor_names(pool, business_id, users).await?;
    Ok(rows
        .into_iter()
        .map(|(action, status, user_id, created_at)| {
            let user_id = user_id.unwrap_or(0).max(0);
            EntityEvent {
                action,
                status: status.filter(|status| status != "null"),
                user_id,
                user_name: names
                    .get(&user_id)
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty()),
                created_at: created_at.unwrap_or_default(),
            }
        })
        .collect())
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
            entries.push(ActivityLog {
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
            });
        }
        let actors = entries
            .iter()
            .map(|entry| entry.user_id)
            .filter(|user_id| *user_id > 0)
            .collect();
        match self.actor_names(business_id, actors).await {
            Ok(names) => {
                for entry in &mut entries {
                    entry.user_name = names.get(&entry.user_id).cloned().unwrap_or_default();
                }
            }
            Err(error) => eprintln!("Failed to resolve activity actor names: {error}"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn a_page_names_only_people_of_the_business() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").expect("ONION_TEST_DATABASE_URL"))
            .await?;
        sqlx::raw_sql(
            "SET FOREIGN_KEY_CHECKS = 0;
             CREATE TEMPORARY TABLE users_fixture LIKE users;
             ALTER TABLE users_fixture RENAME TO users;
             INSERT INTO users (id, email, full_name, password_hash) VALUES
               (1, 'owner@example.invalid', 'Owner', ''), (2, 'member@example.invalid', 'Member', ''),
               (3, 'former@example.invalid', 'Former', ''), (4, 'other@example.invalid', 'Outsider', ''),
               (5, 'unnamed@example.invalid', NULL, '');
             CREATE TEMPORARY TABLE businesses_fixture LIKE businesses;
             ALTER TABLE businesses_fixture RENAME TO businesses;
             INSERT INTO businesses (id, name, owner_id) VALUES (10, 'Ten', 1), (20, 'Twenty', 4);
             CREATE TEMPORARY TABLE members_fixture LIKE authorization_business_members;
             ALTER TABLE members_fixture RENAME TO authorization_business_members;
             INSERT INTO authorization_business_members (business_id, user_id, status) VALUES
               (10, 2, 'active'), (10, 3, 'suspended'), (10, 5, 'active'), (20, 4, 'active');
             CREATE TEMPORARY TABLE activity_fixture LIKE activity_log;
             ALTER TABLE activity_fixture RENAME TO activity_log;
             INSERT INTO activity_log
               (id, owner_id, business_id, app, entity_type, entity_id, action, user_id, created_at) VALUES
               (1, 1, 10, 'flow', 'task', 1, 'created', 1, '2026-01-01 00:00:01'),
               (2, 1, 10, 'flow', 'task', 1, 'updated', 2, '2026-01-01 00:00:02'),
               (3, 1, 10, 'pos', 'order', 1, 'updated', 3, '2026-01-01 00:00:03'),
               (4, 1, 10, 'pos', 'order', 1, 'updated', 4, '2026-01-01 00:00:04'),
               (5, 1, 10, 'pos', 'order', 1, 'updated', 5, '2026-01-01 00:00:05'),
               (6, 1, 10, 'pos', 'order', 1, 'updated', NULL, '2026-01-01 00:00:06'),
               (7, 4, 20, 'pos', 'order', 1, 'updated', 4, '2026-01-01 00:00:07');",
        )
        .execute(&pool)
        .await?;
        let repository = SqlxActivityRepository::new(pool);
        let names = |page: &ActivityPage| {
            page.entries
                .iter()
                .map(|entry| (entry.id, entry.user_name.clone()))
                .collect::<Vec<_>>()
        };
        let page = repository.list_activity(10, "", 50, 0).await.unwrap();
        assert_eq!(page.total, 6);
        assert_eq!(
            names(&page),
            [
                (6, ""),
                (5, ""),
                (4, ""),
                (3, "Former"),
                (2, "Member"),
                (1, "Owner")
            ]
            .map(|(id, name)| (id, name.to_string()))
        );
        let page = repository.list_activity(10, "flow", 1, 1).await.unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(names(&page), [(1, "Owner".to_string())]);
        Ok(())
    }
}
