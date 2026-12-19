use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::MySqlPool;

use crate::auth::AuthUser;
use crate::backplane::Backplane;
use crate::config;
use crate::http::json_response;

#[derive(Debug, Clone, Serialize)]
pub struct ComponentStatus {
    pub name: String,
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<BTreeMap<String, Value>>,
    pub last_checked: String,
}

impl ComponentStatus {
    fn new(name: &str, status: &str, message: &str) -> Self {
        Self {
            name: name.to_string(),
            status: status.to_string(),
            message: message.to_string(),
            details: None,
            last_checked: rfc3339_now(),
        }
    }

    fn with_details(mut self, details: BTreeMap<String, Value>) -> Self {
        self.details = Some(details);
        self
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemStatus {
    pub overall_status: String,
    pub components: BTreeMap<String, ComponentStatus>,
    pub timestamp: String,
}

fn rfc3339_now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[async_trait::async_trait]
pub trait StatusProvider: Send + Sync {
    fn name(&self) -> &'static str;
    async fn get_status(&self) -> ComponentStatus;
}

#[derive(Default)]
pub struct StatusRegistry {
    providers: Vec<Box<dyn StatusProvider>>,
}

impl StatusRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, provider: impl StatusProvider + 'static) {
        self.providers.push(Box::new(provider));
    }

    pub fn default_providers(pool: Option<MySqlPool>, backplane: Option<Arc<Backplane>>) -> Self {
        let mut registry = Self::new();
        registry.register(CacheStatusProvider::new(backplane));
        registry.register(DatabaseStatusProvider::new(pool));
        registry.register(TrinoStatusProvider);
        registry
    }

    pub async fn get_system_status(&self) -> SystemStatus {
        let mut components = BTreeMap::new();
        let mut overall_healthy = true;
        for provider in &self.providers {
            let status = provider.get_status().await;
            if status.status != "healthy" {
                overall_healthy = false;
            }
            components.insert(provider.name().to_string(), status);
        }
        SystemStatus {
            overall_status: if overall_healthy {
                "healthy".to_string()
            } else {
                "unhealthy".to_string()
            },
            components,
            timestamp: rfc3339_now(),
        }
    }
}

pub struct CacheStatusProvider {
    backplane: Option<Arc<Backplane>>,
}

impl CacheStatusProvider {
    pub fn new(backplane: Option<Arc<Backplane>>) -> Self {
        Self { backplane }
    }
}

struct CacheSystemStatus {
    name: &'static str,
    enabled: bool,
    status: &'static str,
    error: String,
}

impl CacheSystemStatus {
    fn to_json(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("name".to_string(), json!(self.name));
        map.insert("enabled".to_string(), json!(self.enabled));
        map.insert("status".to_string(), json!(self.status));
        if !self.error.is_empty() {
            map.insert("error".to_string(), json!(self.error));
        }
        Value::Object(map)
    }
}

fn redis_enabled() -> bool {
    config::env_trimmed("REDIS_ENABLED").eq_ignore_ascii_case("true")
}

fn redis_configured() -> bool {
    if !redis_enabled() {
        return false;
    }
    if !config::env_trimmed("REDIS_URL").is_empty() {
        return true;
    }
    let raw_hosts = config::env_trimmed("REDIS_HOSTS");
    if raw_hosts.is_empty() {
        return true;
    }
    raw_hosts.split(',').any(|host| !host.trim().is_empty())
}

#[async_trait::async_trait]
impl StatusProvider for CacheStatusProvider {
    fn name(&self) -> &'static str {
        "cache"
    }

    async fn get_status(&self) -> ComponentStatus {
        let local = CacheSystemStatus {
            name: "Local Cache (BigCache)",
            enabled: true,
            status: "healthy",
            error: String::new(),
        };
        let redis = if !redis_enabled() {
            CacheSystemStatus {
                name: "Redis Cache",
                enabled: false,
                status: "disabled",
                error: String::new(),
            }
        } else if !redis_configured() {
            CacheSystemStatus {
                name: "Redis Cache",
                enabled: false,
                status: "misconfigured",
                error: "Redis enabled but not properly configured".to_string(),
            }
        } else {
            let healthy = match &self.backplane {
                Some(backplane) => backplane.redis_available().await,
                None => false,
            };
            CacheSystemStatus {
                name: "Redis Cache",
                enabled: true,
                status: if healthy { "healthy" } else { "unhealthy" },
                error: if healthy {
                    String::new()
                } else {
                    "redis cache test failed: value mismatch".to_string()
                },
            }
        };
        let overall_healthy =
            local.status == "healthy" && (redis.status == "healthy" || redis.status == "disabled");
        let mut details = BTreeMap::new();
        details.insert("local_cache".to_string(), local.to_json());
        details.insert("redis_cache".to_string(), redis.to_json());
        let status = if overall_healthy {
            "healthy"
        } else {
            "unhealthy"
        };
        let message = if overall_healthy {
            "Cache system is operating normally"
        } else {
            "Cache system has issues"
        };
        ComponentStatus::new("Cache", status, message).with_details(details)
    }
}

pub struct DatabaseStatusProvider {
    pool: Option<MySqlPool>,
}

impl DatabaseStatusProvider {
    pub fn new(pool: Option<MySqlPool>) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl StatusProvider for DatabaseStatusProvider {
    fn name(&self) -> &'static str {
        "database"
    }

    async fn get_status(&self) -> ComponentStatus {
        let Some(pool) = &self.pool else {
            return ComponentStatus::new(
                "Database",
                "unhealthy",
                "connection pool not initialised",
            );
        };
        let ping = tokio::time::timeout(
            Duration::from_secs(3),
            sqlx::query("SELECT 1").execute(pool),
        )
        .await;
        let ping_error = match ping {
            Ok(Ok(_)) => None,
            Ok(Err(error)) => Some(error.to_string()),
            Err(_) => Some("ping timed out".to_string()),
        };
        let open_connections = pool.size() as i64;
        let max_open_connections = pool.options().get_max_connections() as i64;
        let mut status = "healthy";
        let mut message = "Database is reachable and pool is healthy".to_string();
        if let Some(error) = ping_error {
            status = "unhealthy";
            message = format!("Database ping failed: {error}");
        }
        let mut details = BTreeMap::new();
        details.insert("open_connections".to_string(), json!(open_connections));
        details.insert("in_use".to_string(), json!(0));
        details.insert("idle".to_string(), json!(0));
        details.insert(
            "max_open_connections".to_string(),
            json!(max_open_connections),
        );
        details.insert("wait_count".to_string(), json!(0));
        details.insert("wait_duration_ms".to_string(), json!(0));
        details.insert("max_idle_closed".to_string(), json!(0));
        details.insert("max_lifetime_closed".to_string(), json!(0));
        ComponentStatus::new("Database", status, &message).with_details(details)
    }
}

pub struct TrinoStatusProvider;

fn trino_enabled() -> bool {
    match config::global() {
        Some(config) => config.trino_enabled,
        None => config::env_trimmed("TRINO_ENABLED").eq_ignore_ascii_case("true"),
    }
}

fn trino_host() -> String {
    if let Some(config) = config::global() {
        if !config.trino_host.is_empty() {
            return config.trino_host.clone();
        }
    }
    let host = config::env_trimmed("TRINO_HOST");
    if host.is_empty() {
        "localhost".to_string()
    } else {
        host
    }
}

fn trino_port() -> String {
    let port = config::env_trimmed("TRINO_PORT");
    if port.is_empty() {
        "8080".to_string()
    } else {
        port
    }
}

fn trino_user() -> String {
    match config::global() {
        Some(config) => config.trino_user.clone(),
        None => config::env_trimmed("TRINO_USER"),
    }
}

fn trino_catalog() -> String {
    match config::global() {
        Some(config) => config.trino_catalog.clone(),
        None => config::env_trimmed("TRINO_CATALOG"),
    }
}

fn trino_schema() -> String {
    match config::global() {
        Some(config) => config.trino_schema.clone(),
        None => config::env_trimmed("TRINO_SCHEMA"),
    }
}

fn trino_tls() -> bool {
    match config::global() {
        Some(config) => config.trino_tls,
        None => config::env_trimmed("TRINO_TLS").eq_ignore_ascii_case("true"),
    }
}

fn json_map(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> BTreeMap<String, Value> {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect()
}

#[async_trait::async_trait]
impl StatusProvider for TrinoStatusProvider {
    fn name(&self) -> &'static str {
        "trino"
    }

    async fn get_status(&self) -> ComponentStatus {
        if !trino_enabled() {
            return ComponentStatus::new("Trino", "healthy", "Trino analytics disabled")
                .with_details(json_map([("enabled", json!(false))]));
        }
        let host = trino_host();
        let configured = !host.is_empty() && !trino_user().is_empty();
        let details = json_map([
            ("enabled", json!(true)),
            ("host", json!(host)),
            ("port", json!(trino_port())),
            ("catalog", json!(trino_catalog())),
            ("schema", json!(trino_schema())),
            ("tls", json!(trino_tls())),
            ("connected", json!(false)),
        ]);
        if !configured {
            return ComponentStatus::new(
                "Trino",
                "healthy",
                "Trino enabled but missing TRINO_HOST or TRINO_USER",
            )
            .with_details(details);
        }
        ComponentStatus::new(
            "Trino",
            "healthy",
            "Trino configured but not connected (optional analytics)",
        )
        .with_details(details)
    }
}

pub fn redact_status_details(system_status: &mut SystemStatus) {
    for component in system_status.components.values_mut() {
        component.message.clear();
        component.details = None;
    }
}

pub async fn status_handler(
    State(registry): State<Arc<StatusRegistry>>,
    request: Request,
) -> Response {
    let Some(auth_user) = request.extensions().get::<AuthUser>() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let mut system_status = registry.get_system_status().await;
    if !auth_user.is_console_admin() {
        redact_status_details(&mut system_status);
    }
    let status = if system_status.overall_status != "healthy" {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };
    json_response(status, &system_status)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TEST_ENV_MUTEX;
    use axum::body::Body;
    use axum::http::Request as HttpRequest;
    use axum::Router;
    use tower::ServiceExt;

    struct FixedProvider {
        name: &'static str,
        status: ComponentStatus,
    }

    #[async_trait::async_trait]
    impl StatusProvider for FixedProvider {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn get_status(&self) -> ComponentStatus {
            self.status.clone()
        }
    }

    fn status_system() -> SystemStatus {
        SystemStatus {
            overall_status: "unhealthy".to_string(),
            components: BTreeMap::from([(
                "database".to_string(),
                ComponentStatus {
                    name: "Database".to_string(),
                    status: "unhealthy".to_string(),
                    message: "database ping failed: secret-host:3306".to_string(),
                    details: Some(BTreeMap::from([("host".to_string(), json!("secret-host"))])),
                    last_checked: "2026-01-01T00:00:00Z".to_string(),
                },
            )]),
            timestamp: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn redacts_message_and_details_for_non_console_users() {
        let mut system = status_system();
        redact_status_details(&mut system);
        let component = &system.components["database"];
        assert_eq!(component.message, "");
        assert!(component.details.is_none());
        let serialized = serde_json::to_value(component).unwrap();
        assert!(serialized.get("message").is_none());
        assert!(serialized.get("details").is_none());
    }

    #[tokio::test]
    async fn counts_degraded_components_as_unhealthy() {
        let mut registry = StatusRegistry::new();
        registry.register(FixedProvider {
            name: "trino",
            status: ComponentStatus::new("Trino", "degraded", "ping failed"),
        });
        let system = registry.get_system_status().await;
        assert_eq!(system.overall_status, "unhealthy");
    }

    #[tokio::test]
    async fn status_handler_enforces_auth_redaction_and_503() {
        let mut registry = Arc::new(StatusRegistry::new());
        Arc::get_mut(&mut registry)
            .unwrap()
            .register(FixedProvider {
                name: "database",
                status: ComponentStatus::new("Database", "unhealthy", "database ping failed")
                    .with_details(BTreeMap::from([("host".to_string(), json!("secret-host"))])),
            });
        let app = Router::new()
            .route("/status", axum::routing::get(status_handler))
            .with_state(registry);

        let response = app
            .clone()
            .oneshot(
                HttpRequest::builder()
                    .uri("/status")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

        let mut request = HttpRequest::builder()
            .uri("/status")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(AuthUser {
            user_id: 7,
            business_id: 3,
            ..Default::default()
        });
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        let component = &value["components"]["database"];
        assert!(component.get("message").is_none());
        assert!(component.get("details").is_none());

        let mut request = HttpRequest::builder()
            .uri("/status")
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(AuthUser {
            user_id: 1,
            business_id: 3,
            is_console_admin: true,
            ..Default::default()
        });
        let response = app.oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            value["components"]["database"]["message"],
            json!("database ping failed")
        );
        assert_eq!(
            value["components"]["database"]["details"]["host"],
            json!("secret-host")
        );
    }

    #[tokio::test]
    async fn cache_provider_reports_disabled_redis_as_healthy() {
        let _guard = TEST_ENV_MUTEX.lock().unwrap();
        std::env::remove_var("REDIS_ENABLED");
        let provider = CacheStatusProvider::new(None);
        let component = provider.get_status().await;
        assert_eq!(component.name, "Cache");
        assert_eq!(component.status, "healthy");
        let details = component.details.unwrap();
        assert_eq!(details["local_cache"]["status"], json!("healthy"));
        assert_eq!(details["redis_cache"]["enabled"], json!(false));
        assert_eq!(details["redis_cache"]["status"], json!("disabled"));
    }

    #[tokio::test]
    async fn database_provider_without_pool_is_unhealthy() {
        let provider = DatabaseStatusProvider::new(None);
        let component = provider.get_status().await;
        assert_eq!(component.name, "Database");
        assert_eq!(component.status, "unhealthy");
        assert_eq!(component.message, "connection pool not initialised");
        assert!(component.details.is_none());
    }

    #[tokio::test]
    async fn trino_disabled_is_healthy_with_enabled_false() {
        let _guard = TEST_ENV_MUTEX.lock().unwrap();
        std::env::remove_var("TRINO_ENABLED");
        let provider = TrinoStatusProvider;
        let component = provider.get_status().await;
        assert_eq!(component.status, "healthy");
        assert_eq!(component.message, "Trino analytics disabled");
        assert_eq!(component.details.unwrap()["enabled"], json!(false));
    }
}
