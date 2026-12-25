//! Platform event log: producer outboxes relay into `platform_events`, then
//! registered subscribers fan each fact out before it is marked dispatched.

use async_trait::async_trait;
use chrono::{DateTime, NaiveDateTime, Utc};
use sqlx::{MySqlPool, Row};
use std::fmt;
use std::sync::Arc;

pub const TYPE_ORDER_CREATED: &str = "order_created";
pub const TYPE_MENU_PROFILE_PUBLISHED: &str = "menu.profile.published";
pub const TYPE_MENU_ORDER_CREATED: &str = "menu.order.created";
pub const TYPE_MENU_TABLE_ACTION_REQUESTED: &str = "menu.table.action_requested";
pub const TYPE_MENU_STAMP_EARNED: &str = "menu.loyalty.stamp_earned";

pub const SUBJECT_ORDER: &str = "order";

pub const JOB_NAME: &str = "eventbus.dispatch_events";
pub const SCHEDULE_ENV: &str = "EVENT_DISPATCHER_SCHEDULE";
pub const DEFAULT_SCHEDULE: &str = "* * * * *";

const DEFAULT_BATCH_SIZE: i64 = 100;
const DEDUPE_KEY_LIMIT: usize = 191;

/// A tenant-scoped fact. `payload` is the raw JSON document stored in MySQL.
#[derive(Debug, Clone)]
pub struct Event {
    pub id: u64,
    pub business_id: i64,
    pub event_type: String,
    pub subject_type: String,
    pub subject_id: i64,
    pub occurred_at: NaiveDateTime,
    pub payload: String,
    pub dedupe_key: String,
}

impl Event {
    pub fn payload_value(&self) -> Result<serde_json::Value, String> {
        serde_json::from_str(&self.payload).map_err(|error| error.to_string())
    }

    pub fn occurred_at_utc(&self) -> DateTime<Utc> {
        self.occurred_at.and_utc()
    }
}

#[derive(Debug, Clone)]
pub struct DispatchedEvent {
    pub event: Event,
    pub dispatched_at: NaiveDateTime,
}

#[derive(Debug, Clone)]
pub struct EncodedEvent {
    pub business_id: i64,
    pub event_type: String,
    pub subject_type: String,
    pub subject_id: i64,
    pub occurred_at: NaiveDateTime,
    pub payload: String,
    pub dedupe_key: String,
}

/// Validates a fact envelope without persistence and fills the default
/// subject-scoped dedupe key. Recurring facts carry an explicit key.
pub fn encode_event(mut event: Event) -> Result<EncodedEvent, String> {
    if event.business_id <= 0
        || event.event_type.is_empty()
        || event.subject_type.is_empty()
        || event.subject_id <= 0
    {
        return Err(format!(
            "eventbus: incomplete fact \"{}\"",
            event.event_type
        ));
    }
    if event.payload.is_empty() {
        event.payload = "{}".to_string();
    }
    if serde_json::from_str::<serde_json::Value>(&event.payload).is_err() {
        return Err(format!(
            "eventbus: encode \"{}\": invalid fact JSON",
            event.event_type
        ));
    }
    if event.dedupe_key.is_empty() {
        event.dedupe_key = format!(
            "{}:{}:{}",
            event.event_type, event.subject_type, event.subject_id
        );
    }
    if event.dedupe_key.len() > DEDUPE_KEY_LIMIT {
        return Err("eventbus: dedupe key exceeds 191 bytes".to_string());
    }
    if event.occurred_at == NaiveDateTime::default() {
        event.occurred_at = Utc::now().naive_utc();
    }
    Ok(EncodedEvent {
        business_id: event.business_id,
        event_type: event.event_type,
        subject_type: event.subject_type,
        subject_id: event.subject_id,
        occurred_at: event.occurred_at,
        payload: event.payload,
        dedupe_key: event.dedupe_key,
    })
}

pub fn event_payload_json(value: Option<&serde_json::Value>) -> Result<String, String> {
    match value {
        None => Ok("{}".to_string()),
        Some(serde_json::Value::Null) => Ok("{}".to_string()),
        Some(value) => {
            let encoded = serde_json::to_string(value).map_err(|error| error.to_string())?;
            serde_json::from_str::<serde_json::Value>(&encoded)
                .map_err(|_| "invalid fact JSON".to_string())?;
            Ok(encoded)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadEventError {
    NotFound,
    Storage(String),
}

impl fmt::Display for ReadEventError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(formatter, "event not found"),
            Self::Storage(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for ReadEventError {}

fn event_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Event, String> {
    Ok(Event {
        id: row.try_get::<u64, _>(0).map_err(|e| e.to_string())?,
        business_id: row.try_get::<i64, _>(1).map_err(|e| e.to_string())?,
        event_type: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
        subject_type: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
        subject_id: row.try_get::<i64, _>(4).map_err(|e| e.to_string())?,
        occurred_at: row
            .try_get::<NaiveDateTime, _>(5)
            .map_err(|e| e.to_string())?,
        payload: row.try_get::<String, _>(6).map_err(|e| e.to_string())?,
        dedupe_key: String::new(),
    })
}

const EVENT_COLUMNS: &str =
    "id, business_id, event_type, subject_type, subject_id, CAST(occurred_at AS DATETIME), CAST(payload AS CHAR)";

pub async fn get_event(
    pool: &MySqlPool,
    event_id: u64,
    business_id: i64,
) -> Result<Event, ReadEventError> {
    let query =
        format!("SELECT {EVENT_COLUMNS} FROM platform_events WHERE id = ? AND business_id = ?");
    let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
        .bind(event_id)
        .bind(business_id)
        .fetch_optional(pool)
        .await
        .map_err(|error| ReadEventError::Storage(error.to_string()))?;
    match row {
        Some(row) => event_from_row(&row).map_err(ReadEventError::Storage),
        None => Err(ReadEventError::NotFound),
    }
}

/// Pages events of one type dispatched since the given time, after the given
/// event id, in id order. Reads every business so a worker can catch up.
pub async fn list_dispatched(
    pool: &MySqlPool,
    event_type: &str,
    since: NaiveDateTime,
    after_id: u64,
    limit: i64,
) -> Result<Vec<DispatchedEvent>, String> {
    let query = format!(
        "SELECT {EVENT_COLUMNS}, CAST(dispatched_at AS DATETIME) FROM platform_events \
         WHERE event_type = ? AND dispatched_at >= ? AND id > ? \
         ORDER BY id ASC LIMIT ?"
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
        .bind(event_type)
        .bind(since)
        .bind(after_id)
        .bind(limit)
        .fetch_all(pool)
        .await
        .map_err(|error| error.to_string())?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let event = event_from_row(&row)?;
        let dispatched_at = row
            .try_get::<NaiveDateTime, _>(7)
            .map_err(|error| error.to_string())?;
        out.push(DispatchedEvent {
            event,
            dispatched_at,
        });
    }
    Ok(out)
}

#[async_trait]
pub trait FactSource: Send + Sync {
    async fn pending(&self, limit: i64) -> Result<Vec<Event>, String>;
    async fn mark_relayed(&self, id: u64) -> Result<(), String>;
}

#[async_trait]
pub trait EventSubscriber: Send + Sync {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String>;
}

/// Reads one producer outbox table. Each source owns its local sequence and
/// prefixes its dedupe key so equal keys in different outboxes stay distinct.
pub struct OutboxSource {
    pool: MySqlPool,
    table: &'static str,
    prefix: &'static str,
}

impl OutboxSource {
    pub fn new(pool: MySqlPool, table: &'static str, prefix: &'static str) -> Self {
        Self {
            pool,
            table,
            prefix,
        }
    }
}

#[async_trait]
impl FactSource for OutboxSource {
    async fn pending(&self, limit: i64) -> Result<Vec<Event>, String> {
        let query = format!(
            "SELECT id, business_id, event_type, subject_type, subject_id, \
                    CAST(payload AS CHAR), dedupe_key, CAST(occurred_at AS DATETIME) \
             FROM {} WHERE relayed_at IS NULL ORDER BY id LIMIT ?",
            self.table
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(limit)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        let mut facts = Vec::with_capacity(rows.len());
        for row in rows {
            let raw_key: String = row.try_get(6).map_err(|error| error.to_string())?;
            facts.push(Event {
                id: row
                    .try_get::<u64, _>(0)
                    .map_err(|error| error.to_string())?,
                business_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|error| error.to_string())?,
                event_type: row
                    .try_get::<String, _>(2)
                    .map_err(|error| error.to_string())?,
                subject_type: row
                    .try_get::<String, _>(3)
                    .map_err(|error| error.to_string())?,
                subject_id: row
                    .try_get::<i64, _>(4)
                    .map_err(|error| error.to_string())?,
                payload: row
                    .try_get::<String, _>(5)
                    .map_err(|error| error.to_string())?,
                occurred_at: row
                    .try_get::<NaiveDateTime, _>(7)
                    .map_err(|error| error.to_string())?,
                dedupe_key: format!("{}{}", self.prefix, raw_key),
            });
        }
        Ok(facts)
    }

    async fn mark_relayed(&self, id: u64) -> Result<(), String> {
        let query = format!(
            "UPDATE {} SET relayed_at = CURRENT_TIMESTAMP WHERE id = ? AND relayed_at IS NULL",
            self.table
        );
        sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

pub struct Publisher {
    pool: MySqlPool,
}

impl Publisher {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn record(&self, event: Event) -> Result<(), String> {
        let record = encode_event(event)?;
        sqlx::query(
            "INSERT INTO platform_events \
               (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON DUPLICATE KEY UPDATE id = id",
        )
        .bind(record.business_id)
        .bind(record.event_type)
        .bind(record.subject_type)
        .bind(record.subject_id)
        .bind(record.payload)
        .bind(record.dedupe_key)
        .bind(record.occurred_at)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
pub struct DispatchOutcome {
    pub dispatched: usize,
    pub relay_errors: Vec<String>,
}

pub struct Dispatcher {
    pool: MySqlPool,
    publisher: Publisher,
    sources: Vec<Arc<dyn FactSource>>,
    subscribers: Vec<Arc<dyn EventSubscriber>>,
    batch_size: i64,
}

impl Dispatcher {
    pub fn new(pool: MySqlPool, subscribers: Vec<Arc<dyn EventSubscriber>>) -> Self {
        Self {
            publisher: Publisher::new(pool.clone()),
            pool,
            sources: Vec::new(),
            subscribers,
            batch_size: DEFAULT_BATCH_SIZE,
        }
    }

    pub fn with_batch_size(mut self, batch_size: i64) -> Self {
        if batch_size > 0 {
            self.batch_size = batch_size;
        }
        self
    }

    pub fn with_sources(mut self, sources: Vec<Arc<dyn FactSource>>) -> Self {
        self.sources = sources;
        self
    }

    /// Relays producer outboxes, then distributes one batch of undispatched
    /// facts. A subscriber failure is logged and leaves the event for retry;
    /// relay failures are returned after the batch has still been distributed.
    pub async fn dispatch_batch(&self) -> Result<DispatchOutcome, String> {
        let relay_errors = self.relay().await;
        let query = format!(
            "SELECT {EVENT_COLUMNS} FROM platform_events \
             WHERE dispatched_at IS NULL ORDER BY id ASC LIMIT ?"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(self.batch_size)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| format!("listing undispatched events: {error}"))?;
        let mut events = Vec::with_capacity(rows.len());
        for row in rows {
            events.push(event_from_row(&row)?);
        }
        let mut dispatched = 0;
        for event in events {
            match self.dispatch_one(&event).await {
                Ok(()) => dispatched += 1,
                Err(error) => eprintln!(
                    "eventbus: failed to distribute event event_id={} business_id={} event_type={}: {error}",
                    event.id, event.business_id, event.event_type
                ),
            }
        }
        Ok(DispatchOutcome {
            dispatched,
            relay_errors,
        })
    }

    async fn dispatch_one(&self, event: &Event) -> Result<(), String> {
        for subscriber in &self.subscribers {
            subscriber
                .dispatch_event(event)
                .await
                .map_err(|error| format!("dispatching event to subscriber: {error}"))?;
        }
        // Subscribers commit their queues independently and idempotently by
        // event id, so mark only after every subscriber accepted the fact.
        sqlx::query(
            "UPDATE platform_events SET dispatched_at = NOW() \
             WHERE id = ? AND dispatched_at IS NULL",
        )
        .bind(event.id)
        .execute(&self.pool)
        .await
        .map_err(|error| format!("marking dispatched: {error}"))?;
        Ok(())
    }

    async fn relay(&self) -> Vec<String> {
        let mut failures = Vec::new();
        for source in &self.sources {
            let facts = match source.pending(self.batch_size).await {
                Ok(facts) => facts,
                Err(error) => {
                    failures.push(format!("read producer facts: {error}"));
                    continue;
                }
            };
            for fact in facts {
                let id = fact.id;
                if let Err(error) = self.publisher.record(fact).await {
                    failures.push(format!("archive producer fact: {error}"));
                    break;
                }
                if let Err(error) = source.mark_relayed(id).await {
                    failures.push(format!("acknowledge producer fact: {error}"));
                    break;
                }
            }
        }
        failures
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct RecordingSubscriber {
        fail_next: AtomicBool,
        seen: std::sync::Mutex<Vec<u64>>,
    }

    #[async_trait::async_trait]
    impl EventSubscriber for RecordingSubscriber {
        async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
            self.seen.lock().unwrap().push(event.id);
            if self.fail_next.swap(false, Ordering::SeqCst) {
                return Err("consumer unavailable".into());
            }
            Ok(())
        }
    }

    #[tokio::test]
    #[ignore = "requires isolated MySQL fixture"]
    async fn relay_and_dispatch_retry_then_mark_dispatched() -> sqlx::Result<()> {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/eventbus").await?;
        sqlx::raw_sql(
            "DROP TABLE IF EXISTS platform_events;
             DROP TABLE IF EXISTS booking_outbox;
             CREATE TABLE platform_events (
               id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
               business_id BIGINT NOT NULL,
               event_type VARCHAR(64) NOT NULL,
               subject_type VARCHAR(64) NOT NULL,
               subject_id BIGINT NOT NULL,
               payload JSON NOT NULL,
               dedupe_key VARCHAR(191) NOT NULL,
               occurred_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
               dispatched_at TIMESTAMP NULL DEFAULT NULL,
               created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
               UNIQUE KEY uk_platform_events_dedupe (business_id, dedupe_key)
             );
             CREATE TABLE booking_outbox (
               id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
               business_id BIGINT NOT NULL,
               event_type VARCHAR(64) NOT NULL,
               subject_type VARCHAR(64) NOT NULL,
               subject_id BIGINT NOT NULL,
               payload JSON NOT NULL,
               dedupe_key VARCHAR(191) NOT NULL,
               occurred_at TIMESTAMP NOT NULL,
               relayed_at TIMESTAMP NULL,
               UNIQUE KEY uk_booking_outbox_dedupe (business_id, dedupe_key)
             );",
        )
        .execute(&pool)
        .await?;
        sqlx::query(
            "INSERT INTO booking_outbox \
               (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
             VALUES (7, 'customer_contact_captured', 'booking_appointment', 9, \
                     JSON_OBJECT('name', 'Ada'), 'same-key', NOW())",
        )
        .execute(&pool)
        .await?;
        let subscriber = Arc::new(RecordingSubscriber {
            fail_next: AtomicBool::new(true),
            seen: std::sync::Mutex::new(Vec::new()),
        });
        let sources: Vec<Arc<dyn FactSource>> = vec![Arc::new(OutboxSource::new(
            pool.clone(),
            "booking_outbox",
            "booking:",
        ))];
        let subscriber_trait: Arc<dyn EventSubscriber> = subscriber.clone();
        let dispatcher =
            Dispatcher::new(pool.clone(), vec![subscriber_trait]).with_sources(sources);

        let first = dispatcher.dispatch_batch().await.unwrap();
        assert_eq!(first.dispatched, 0);
        assert!(first.relay_errors.is_empty());
        let archived: (String, Option<chrono::NaiveDateTime>) = sqlx::query_as(
            "SELECT dedupe_key, CAST(dispatched_at AS DATETIME) FROM platform_events",
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(archived.0, "booking:same-key");
        assert!(archived.1.is_none());
        let relayed: Option<chrono::NaiveDateTime> =
            sqlx::query_scalar("SELECT CAST(relayed_at AS DATETIME) FROM booking_outbox")
                .fetch_one(&pool)
                .await?;
        assert!(relayed.is_some());

        let second = dispatcher.dispatch_batch().await.unwrap();
        assert_eq!(second.dispatched, 1);
        assert_eq!(*subscriber.seen.lock().unwrap(), vec![1, 1]);
        let dispatched_at: Option<chrono::NaiveDateTime> =
            sqlx::query_scalar("SELECT CAST(dispatched_at AS DATETIME) FROM platform_events")
                .fetch_one(&pool)
                .await?;
        assert!(dispatched_at.is_some());
        Ok(())
    }

    fn fact(event_type: &str, dedupe_key: &str) -> Event {
        Event {
            id: 1,
            business_id: 7,
            event_type: event_type.into(),
            subject_type: "order".into(),
            subject_id: 42,
            occurred_at: NaiveDateTime::default(),
            payload: r#"{"order_id":42}"#.into(),
            dedupe_key: dedupe_key.into(),
        }
    }

    #[test]
    fn encode_fills_a_subject_dedupe_key_and_timestamp() {
        let encoded = encode_event(fact("order_created", "")).unwrap();
        assert_eq!(encoded.dedupe_key, "order_created:order:42");
        assert!(encoded.occurred_at > NaiveDateTime::default());
        assert_eq!(encoded.payload, r#"{"order_id":42}"#);
    }

    #[test]
    fn encode_rejects_incomplete_facts_and_oversized_keys() {
        let mut incomplete = fact("", "");
        assert!(encode_event(incomplete.clone()).is_err());
        incomplete.event_type = "order_created".into();
        incomplete.subject_id = 0;
        assert!(encode_event(incomplete).is_err());
        let oversized = fact("order_created", &"x".repeat(192));
        assert!(encode_event(oversized).is_err());
        let mut invalid = fact("order_created", "");
        invalid.payload = "not json".into();
        assert!(encode_event(invalid).is_err());
    }

    #[test]
    fn payload_json_preserves_encoded_documents() {
        assert_eq!(event_payload_json(None).unwrap(), "{}");
        let value = serde_json::json!({"a": 1, "b": "x"});
        let raw = event_payload_json(Some(&value)).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&raw).unwrap(),
            value
        );
    }
}
