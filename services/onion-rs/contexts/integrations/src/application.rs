use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;

use crate::domain::{Integration, IntegrationError};

const MAX_CONFIG_BYTES: usize = 8 << 10;
const SECRET_KEY_FRAGMENTS: &[&str] = &[
    "secret",
    "token",
    "key",
    "password",
    "passwd",
    "credential",
    "authorization",
    "private",
];

#[async_trait]
pub trait IntegrationRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Integration>, IntegrationError>;
    async fn connect(
        &self,
        business_id: i64,
        provider: &str,
        config: &[u8],
    ) -> Result<i64, IntegrationError>;
    async fn disconnect(
        &self,
        business_id: i64,
        integration_id: i64,
    ) -> Result<(), IntegrationError>;
}

#[async_trait]
pub trait IntegrationsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct IntegrationsService {
    repository: Arc<dyn IntegrationRepository>,
    tenant: Arc<dyn IntegrationsTenantResolver>,
}

impl IntegrationsService {
    pub fn new(
        repository: Arc<dyn IntegrationRepository>,
        tenant: Arc<dyn IntegrationsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Integration>, IntegrationError> {
        self.repository.list(business_id).await
    }

    pub async fn connect(
        &self,
        business_id: i64,
        provider: &str,
        config: Vec<u8>,
    ) -> Result<i64, IntegrationError> {
        let provider = provider.trim().to_lowercase();
        if provider != "stripe" {
            return Err(IntegrationError::InvalidProvider);
        }
        let config = if config.is_empty() {
            b"{}".to_vec()
        } else {
            config
        };
        let valid_object = config.len() <= MAX_CONFIG_BYTES
            && serde_json::from_slice::<Value>(&config)
                .map(|value| value.is_object())
                .unwrap_or(false);
        if !valid_object {
            return Err(IntegrationError::InvalidConfig);
        }
        self.repository
            .connect(business_id, &provider, &config)
            .await
    }

    pub async fn disconnect(
        &self,
        business_id: i64,
        integration_id: i64,
    ) -> Result<(), IntegrationError> {
        if integration_id == 0 {
            return Err(IntegrationError::Other(
                "integration id is required".to_string(),
            ));
        }
        self.repository
            .disconnect(business_id, integration_id)
            .await
    }
}

fn is_secret_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    SECRET_KEY_FRAGMENTS
        .iter()
        .any(|fragment| lower.contains(fragment))
}

fn redact_value(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut redacted = serde_json::Map::new();
            for (key, child) in map {
                if is_secret_key(&key) {
                    redacted.insert(key, Value::String("[redacted]".to_string()));
                } else {
                    redacted.insert(key, redact_value(child));
                }
            }
            Value::Object(redacted)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(redact_value).collect()),
        other => other,
    }
}

/// Masks secret-looking values anywhere in a stored config.
pub fn redact_config(raw: &[u8]) -> Vec<u8> {
    if raw.is_empty() {
        return Vec::new();
    }
    let value: Value = match serde_json::from_slice(raw) {
        Ok(value) => value,
        Err(_) => return b"{}".to_vec(),
    };
    serde_json::to_vec(&redact_value(value)).unwrap_or_else(|_| b"{}".to_vec())
}
