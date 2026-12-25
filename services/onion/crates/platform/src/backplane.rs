use crate::config::env_trimmed;
pub mod realtime;
use redis::{
    aio::{ConnectionManager, ConnectionManagerConfig},
    Client, IntoConnectionInfo, RedisResult,
};
use std::{env, time::Duration};
use tokio::{sync::OnceCell, time::timeout};

/// Everything stored under `cache:`. Clearing a pattern means reading every key in Redis, so
/// `invalidate` only does it for these, and `cache_string` stores no other `cache:` key.
const CACHED: [&str; 3] = [
    "cache:careers:",
    "cache:careers_public:",
    "cache:subscription:business:",
];

fn is_cacheable(key: &str) -> bool {
    !key.starts_with("cache:") || CACHED.iter().any(|prefix| key.starts_with(prefix))
}

/// Whether anything stored could match the pattern.
fn may_be_cached(pattern: &str) -> bool {
    let start = pattern.split('*').next().unwrap_or_default();
    CACHED
        .iter()
        .any(|prefix| start.starts_with(prefix) || prefix.starts_with(start))
}

struct Node {
    client: Client,
    manager: OnceCell<ConnectionManager>,
}

impl Node {
    async fn connection(&self) -> RedisResult<ConnectionManager> {
        self.manager
            .get_or_try_init(|| async {
                let config = ConnectionManagerConfig::new().set_number_of_retries(1);
                ConnectionManager::new_with_config(self.client.clone(), config).await
            })
            .await
            .cloned()
    }

    async fn delete(&self, pattern: &str) -> RedisResult<()> {
        let mut conn = self.connection().await?;
        if !pattern.contains('*') {
            return redis::cmd("DEL").arg(pattern).query_async(&mut conn).await;
        }
        let mut cursor = 0u64;
        loop {
            let (next, keys): (u64, Vec<Vec<u8>>) = redis::cmd("SCAN")
                .arg(cursor)
                .arg("MATCH")
                .arg(pattern)
                .arg("COUNT")
                .arg(200)
                .query_async(&mut conn)
                .await?;
            for batch in keys.chunks(200) {
                let mut pipeline = redis::pipe();
                for key in batch {
                    pipeline.cmd("DEL").arg(key).ignore();
                }
                pipeline.query_async::<()>(&mut conn).await?;
            }
            cursor = next;
            if cursor == 0 {
                return Ok(());
            }
        }
    }
}

pub struct Backplane {
    tickets: tokio::sync::Mutex<hashlink::LinkedHashMap<String, realtime::Ticket>>,
    events: tokio::sync::broadcast::Sender<realtime::Event>,
    nodes: Vec<Node>,
    local_strings:
        tokio::sync::Mutex<hashlink::LinkedHashMap<String, (tokio::time::Instant, String)>>,
}

impl Backplane {
    pub async fn cache_string(&self, key: &str, value: &str, ttl: Duration) {
        if !is_cacheable(key) {
            debug_assert!(false, "add {key} to CACHED, or it will never be cleared");
            eprintln!("Not cached because it would never be cleared: {key}");
            return;
        }
        let key = format!("string-{key}");
        let expires = tokio::time::Instant::now() + ttl;
        let write = async {
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    continue;
                };
                if redis::cmd("SET")
                    .arg(&key)
                    .arg(value)
                    .arg("PX")
                    .arg(ttl.as_millis() as u64)
                    .query_async::<()>(&mut conn)
                    .await
                    .is_ok()
                {
                    return true;
                }
            }
            false
        };
        let written = timeout(Duration::from_secs(3), write)
            .await
            .unwrap_or(false);
        if !self.nodes.is_empty() && !written {
            eprintln!("Redis string write failed; using process-local cache");
        }
        let mut local = self.local_strings.lock().await;
        local.insert(key, (expires, value.to_owned()));
        if local.len() > 100_000 {
            local.pop_front();
        }
    }
    pub async fn cached_string(&self, key: &str) -> Option<String> {
        let key = format!("string-{key}");
        {
            let mut local = self.local_strings.lock().await;
            if let Some((expires, value)) = local.get(&key) {
                if *expires > tokio::time::Instant::now() {
                    return Some(value.clone());
                }
                local.remove(&key);
            }
        }
        let lookup = async {
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    continue;
                };
                match redis::cmd("GET")
                    .arg(&key)
                    .query_async::<Option<String>>(&mut conn)
                    .await
                {
                    Ok(Some(value)) if value.starts_with('"') => {
                        return serde_json::from_str(&value).ok()
                    }
                    Ok(Some(value)) => return Some(value),
                    Ok(None) => return None,
                    Err(_) => continue,
                }
            }
            None
        };
        timeout(Duration::from_secs(3), lookup).await.ok().flatten()
    }
    /// Stores a one-time value in Redis only (no local fallback). Returns false
    /// when Redis is disabled or every node fails.
    pub async fn redis_set_ex(&self, key: &str, value: &[u8], ttl: Duration) -> bool {
        for node in &self.nodes {
            let Ok(mut conn) = node.connection().await else {
                continue;
            };
            let result = timeout(Duration::from_secs(3), async {
                redis::cmd("SET")
                    .arg(key)
                    .arg(value)
                    .arg("PX")
                    .arg(ttl.as_millis() as u64)
                    .query_async::<()>(&mut conn)
                    .await
            })
            .await;
            if matches!(result, Ok(Ok(()))) {
                return true;
            }
        }
        false
    }

    /// Atomically reads and removes a one-time value from Redis only.
    pub async fn redis_get_del(&self, key: &str) -> Option<Vec<u8>> {
        for node in &self.nodes {
            let Ok(mut conn) = node.connection().await else {
                continue;
            };
            let result = timeout(Duration::from_millis(500), async {
                redis::cmd("GETDEL")
                    .arg(key)
                    .query_async::<Option<Vec<u8>>>(&mut conn)
                    .await
            })
            .await;
            if let Ok(Ok(value)) = result {
                return value;
            }
        }
        None
    }

    pub fn from_env() -> Result<Self, String> {
        if !env_trimmed("REDIS_ENABLED").eq_ignore_ascii_case("true") {
            return Ok(Self::new(Vec::new()));
        }
        let url = env_trimmed("REDIS_URL");
        if !url.is_empty() {
            if let Ok(client) = Client::open(url) {
                return Ok(Self::new(vec![client]));
            }
            eprintln!("invalid REDIS_URL; falling back to REDIS_HOSTS");
        }
        let hosts = env_trimmed("REDIS_HOSTS");
        let hosts = if hosts.is_empty() {
            "localhost:6379"
        } else {
            hosts.as_str()
        };
        let mut clients = Vec::new();
        for host in hosts.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let mut info = format!("redis://{host}/")
                .into_connection_info()
                .map_err(|_| "invalid Redis host")?;
            info.redis.username = env::var("REDIS_USERNAME").ok().filter(|s| !s.is_empty());
            info.redis.password = env::var("REDIS_PASSWORD").ok().filter(|s| !s.is_empty());
            clients.push(Client::open(info).map_err(|_| "invalid Redis configuration")?);
        }
        if clients.is_empty() {
            return Err("REDIS_HOSTS contains no usable host".into());
        }
        Ok(Self::new(clients))
    }

    /// A backplane whose only Redis node refuses every connection.
    #[cfg(test)]
    pub(crate) fn unreachable_for_tests() -> Self {
        Self::new(vec![Client::open("redis://127.0.0.1:1/").unwrap()])
    }

    fn new(clients: Vec<Client>) -> Self {
        Self {
            tickets: Default::default(),
            events: tokio::sync::broadcast::channel(1024).0,
            local_strings: Default::default(),
            nodes: clients
                .into_iter()
                .map(|client| Node {
                    client,
                    manager: OnceCell::new(),
                })
                .collect(),
        }
    }

    /// Clears cached strings. Patterns nothing is stored under cost nothing.
    pub async fn invalidate(&self, patterns: &[String]) {
        let patterns: Vec<_> = patterns.iter().filter(|p| may_be_cached(p)).collect();
        if patterns.is_empty() {
            return;
        }
        {
            let mut local = self.local_strings.lock().await;
            let keys: Vec<String> = local
                .keys()
                .filter(|key| {
                    let key = key.strip_prefix("string-").unwrap_or(key);
                    patterns
                        .iter()
                        .any(|pattern| cache_pattern_matches(pattern, key))
                })
                .cloned()
                .collect();
            for key in keys {
                local.remove(&key);
            }
        }
        for pattern in patterns {
            let result = timeout(Duration::from_secs(3), async {
                let mut failed = false;
                for node in &self.nodes {
                    if node.delete(&format!("string-{pattern}")).await.is_err() {
                        failed = true;
                    }
                }
                !failed
            })
            .await;
            if !matches!(result, Ok(true)) {
                eprintln!("Redis cache invalidation failed");
            }
        }
    }

    pub fn redis_configured(&self) -> bool {
        !self.nodes.is_empty()
    }

    /// Probes Redis with PING. Used for opt-in idempotency storage and the
    /// status endpoint's cache provider.
    pub async fn redis_available(&self) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        timeout(Duration::from_secs(2), async {
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    continue;
                };
                if let Ok(reply) = redis::cmd("PING").query_async::<String>(&mut conn).await {
                    if reply.eq_ignore_ascii_case("pong") {
                        return true;
                    }
                }
            }
            false
        })
        .await
        .unwrap_or(false)
    }

    pub async fn set_nx_raw(&self, key: &str, value: &[u8], ttl: Duration) -> Result<bool, String> {
        if self.nodes.is_empty() {
            return Err("Redis is not configured".to_string());
        }
        let ttl_ms = ttl.as_millis().max(1) as u64;
        timeout(Duration::from_secs(3), async {
            let mut last_error = None;
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    last_error = Some("Redis connection failed".to_string());
                    continue;
                };
                match redis::cmd("SET")
                    .arg(key)
                    .arg(value)
                    .arg("PX")
                    .arg(ttl_ms)
                    .arg("NX")
                    .query_async::<Option<String>>(&mut conn)
                    .await
                {
                    Ok(result) => return Ok(result.is_some()),
                    Err(error) => last_error = Some(error.to_string()),
                }
            }
            Err(last_error.unwrap_or_else(|| "Redis SET NX failed".to_string()))
        })
        .await
        .unwrap_or_else(|_| Err("Redis operation timed out".to_string()))
    }

    pub async fn get_raw(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        if self.nodes.is_empty() {
            return Err("Redis is not configured".to_string());
        }
        timeout(Duration::from_secs(3), async {
            let mut last_error = None;
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    last_error = Some("Redis connection failed".to_string());
                    continue;
                };
                match redis::cmd("GET")
                    .arg(key)
                    .query_async::<Option<Vec<u8>>>(&mut conn)
                    .await
                {
                    Ok(value) => return Ok(value),
                    Err(error) => last_error = Some(error.to_string()),
                }
            }
            Err(last_error.unwrap_or_else(|| "Redis GET failed".to_string()))
        })
        .await
        .unwrap_or_else(|_| Err("Redis operation timed out".to_string()))
    }

    pub async fn put_raw(&self, key: &str, value: &[u8], ttl: Duration) -> Result<bool, String> {
        if self.nodes.is_empty() {
            return Err("Redis is not configured".to_string());
        }
        let ttl_ms = ttl.as_millis().max(1) as u64;
        timeout(Duration::from_secs(3), async {
            let mut last_error = None;
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    last_error = Some("Redis connection failed".to_string());
                    continue;
                };
                match redis::cmd("SET")
                    .arg(key)
                    .arg(value)
                    .arg("PX")
                    .arg(ttl_ms)
                    .query_async::<()>(&mut conn)
                    .await
                {
                    Ok(()) => return Ok(true),
                    Err(error) => last_error = Some(error.to_string()),
                }
            }
            Err(last_error.unwrap_or_else(|| "Redis SET failed".to_string()))
        })
        .await
        .unwrap_or_else(|_| Err("Redis operation timed out".to_string()))
    }

    pub async fn delete_raw(&self, key: &str) -> Result<(), String> {
        if self.nodes.is_empty() {
            return Err("Redis is not configured".to_string());
        }
        timeout(Duration::from_secs(3), async {
            let mut last_error = None;
            for node in &self.nodes {
                let Ok(mut conn) = node.connection().await else {
                    last_error = Some("Redis connection failed".to_string());
                    continue;
                };
                match redis::cmd("DEL")
                    .arg(key)
                    .query_async::<i64>(&mut conn)
                    .await
                {
                    Ok(_) => return Ok(()),
                    Err(error) => last_error = Some(error.to_string()),
                }
            }
            Err(last_error.unwrap_or_else(|| "Redis DEL failed".to_string()))
        })
        .await
        .unwrap_or_else(|_| Err("Redis operation timed out".to_string()))
    }

    pub async fn notification_updated(&self, user: i64) {
        self.publish(&format!("user:{user}"), "notification.updated", user)
            .await
    }

    pub async fn publish(&self, topic: &str, kind: &str, entity: i64) {
        self.publish_as(topic, kind, entity, 0).await
    }
    pub async fn publish_as(&self, topic: &str, kind: &str, entity: i64, actor_id: i64) {
        self.publish_all(actor_id, [(topic.into(), kind, entity)])
            .await
    }
    /// Publishes the topic, kind and entity of each event in order, many at a time.
    pub async fn publish_all(
        &self,
        actor_id: i64,
        events: impl IntoIterator<Item = (String, &str, i64)>,
    ) {
        let events: Vec<_> = events
            .into_iter()
            .map(|(topic, kind, entity_id)| realtime::Event {
                topic,
                kind: kind.into(),
                entity_id,
                actor_id,
            })
            .collect();
        let Some(node) = self.nodes.first() else {
            for event in events {
                let _ = self.events.send(event);
            }
            return;
        };
        for events in events.chunks(200) {
            let result = timeout(Duration::from_secs(3), async {
                let mut conn = node.connection().await?;
                let mut pipeline = redis::pipe();
                for event in events {
                    pipeline
                        .cmd("PUBLISH")
                        .arg("wsbus-events")
                        .arg(serde_json::to_string(event).expect("event fields are JSON scalars"))
                        .ignore();
                }
                pipeline.query_async::<()>(&mut conn).await
            })
            .await;
            if !matches!(result, Ok(Ok(_))) {
                for event in events {
                    let _ = self.events.send(event.clone());
                }
                eprintln!("Redis event publication failed");
            }
        }
    }
}

fn cache_pattern_matches(pattern: &str, key: &str) -> bool {
    let pattern = pattern.as_bytes();
    let key = key.as_bytes();
    let (mut p, mut k) = (0usize, 0usize);
    let (mut star, mut mark) = (None, 0usize);
    while k < key.len() {
        if p < pattern.len() && pattern[p] == key[k] {
            p += 1;
            k += 1;
        } else if p < pattern.len() && pattern[p] == b'*' {
            star = Some(p);
            p += 1;
            mark = k;
        } else if let Some(star_pos) = star {
            p = star_pos + 1;
            mark += 1;
            k = mark;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == b'*' {
        p += 1;
    }
    p == pattern.len()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use futures_util::StreamExt;

    /// How many times the server has been asked to list keys.
    async fn client_scans(conn: &mut redis::aio::MultiplexedConnection) -> u64 {
        let stats: String = redis::cmd("INFO")
            .arg("commandstats")
            .query_async(conn)
            .await
            .unwrap();
        stats
            .lines()
            .find_map(|line| line.strip_prefix("cmdstat_scan:calls="))
            .and_then(|line| line.split(',').next())
            .map_or(0, |calls| calls.parse().unwrap())
    }

    #[test]
    fn only_keys_that_can_be_cleared_are_cached() {
        for key in [
            crate::subscription::subscription_access_cache_key(7),
            "cache:careers:live".into(),
            "cache:careers_public:7:list".into(),
            "pos:public-order-token:7:9".into(),
        ] {
            assert!(is_cacheable(&key), "{key}");
        }
        assert!(!is_cacheable("cache:order:7:list"));
        for (pattern, expected) in [
            ("cache:subscription:business:7:*", true),
            ("cache:subscription:business:7", true),
            ("cache:careers:*", true),
            ("cache:*", true),
            ("cache:c*", true),
            ("cache:customer:7:*", false),
            ("cache:user:*:business:7:me", false),
            ("crm:dashboard:7|domain=v2", false),
        ] {
            assert_eq!(may_be_cached(pattern), expected, "{pattern}");
        }
    }

    #[tokio::test]
    #[ignore = "requires a private Redis Unix socket"]
    async fn notification_invalidation_and_fanout() {
        let socket = env::var("TEST_REDIS_SOCKET").unwrap();
        let client = Client::open(redis::ConnectionInfo {
            addr: redis::ConnectionAddr::Unix(socket.into()),
            redis: Default::default(),
        })
        .unwrap();
        let mut conn = client.get_multiplexed_async_connection().await.unwrap();
        let mut receiver = client.get_async_pubsub().await.unwrap();
        receiver.subscribe("wsbus-events").await.unwrap();
        let reader = Backplane::new(vec![client.clone()]);
        let backplane = Backplane::new(vec![client]);
        let user = crate::auth::AuthUser {
            user_id: 42,
            ..Default::default()
        };
        let token = backplane.issue(&user).await.unwrap();
        let (local, remote) = tokio::join!(backplane.consume(&token), reader.consume(&token));
        assert_eq!(
            [local, remote].into_iter().flatten().collect::<Vec<_>>(),
            [42]
        );
        let key = "pos:public-order-token:17:19";
        backplane
            .cache_string(key, "issued", Duration::from_secs(3600))
            .await;
        assert_eq!(reader.cached_string(key).await.as_deref(), Some("issued"));
        let ttl: i64 = redis::cmd("TTL")
            .arg(format!("string-{key}"))
            .query_async(&mut conn)
            .await
            .unwrap();
        assert!((3590..=3600).contains(&ttl));
        let offline = Backplane::new(vec![]);
        offline
            .cache_string(key, "local", Duration::from_secs(60))
            .await;
        assert_eq!(offline.cached_string(key).await.as_deref(), Some("local"));
        offline.cache_string(key, "expired", Duration::ZERO).await;
        assert_eq!(offline.cached_string(key).await, None);
        for encoded in ["synthetic", r#""synthetic""#] {
            redis::cmd("SET")
                .arg("string-pos:public-order-token:7:9")
                .arg(encoded)
                .query_async::<()>(&mut conn)
                .await
                .unwrap();
            assert_eq!(
                backplane
                    .cached_string("pos:public-order-token:7:9")
                    .await
                    .as_deref(),
                Some("synthetic")
            );
            assert_eq!(
                backplane.cached_string("pos:public-order-token:8:9").await,
                None
            );
        }
        let access = "cache:subscription:business:7:access";
        let other = "cache:subscription:business:70:access";
        for key in [access, other, "cache:careers:live"] {
            backplane
                .cache_string(key, "stored", Duration::from_secs(60))
                .await;
        }
        // Enough other keys that a scan needs several round trips.
        let mut fill = redis::pipe();
        for n in 0..1000 {
            fill.cmd("SET").arg(format!("session:{n}")).arg(1).ignore();
        }
        fill.query_async::<()>(&mut conn).await.unwrap();
        let mut scans = client_scans(&mut conn).await;
        backplane
            .invalidate(&[
                "cache:order:7:*".into(),
                "cache:user:*:business:7:me".into(),
            ])
            .await;
        assert_eq!(client_scans(&mut conn).await, scans, "nothing to look for");
        backplane
            .invalidate(&["cache:subscription:business:7:*".into()])
            .await;
        assert!(client_scans(&mut conn).await > scans);
        for (key, expected) in [(access, None), (other, Some("stored"))] {
            // The other process has no local copy, so this reads Redis.
            assert_eq!(reader.cached_string(key).await.as_deref(), expected);
            assert_eq!(backplane.cached_string(key).await.as_deref(), expected);
        }
        // A name without a wildcard is deleted directly.
        scans = client_scans(&mut conn).await;
        backplane.invalidate(&["cache:careers:live".into()]).await;
        assert_eq!(client_scans(&mut conn).await, scans);
        let live = backplane.cached_string("cache:careers:live").await;
        assert_eq!(live, None);
        let kept: i64 = redis::cmd("EXISTS")
            .arg("session:7")
            .query_async(&mut conn)
            .await
            .unwrap();
        assert_eq!(kept, 1);
        backplane.notification_updated(7).await;
        let message = timeout(Duration::from_secs(3), receiver.on_message().next())
            .await
            .unwrap()
            .unwrap();
        let value: serde_json::Value = serde_json::from_slice(message.get_payload_bytes()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"topic":"user:7","type":"notification.updated","entity_id":7})
        );
        // More events than fit in one round trip.
        backplane
            .publish_all(
                9,
                (1..=450).map(|n| (format!("task:{n}"), "task.created", n)),
            )
            .await;
        for n in 1..=450 {
            let message = timeout(Duration::from_secs(3), receiver.on_message().next())
                .await
                .unwrap()
                .unwrap();
            let value: serde_json::Value =
                serde_json::from_slice(message.get_payload_bytes()).unwrap();
            assert_eq!(
                value,
                serde_json::json!({"topic":format!("task:{n}"),"type":"task.created","entity_id":n,"actor_id":9})
            );
        }
    }
}
