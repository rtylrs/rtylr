use crate::domain::{signed, Access, INPUTS, METRICS};
use onion_platform::{auth::JwtHelper, tenant::TenantResolver};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub struct File {
    pub uuid: String,
    pub name: String,
    pub size: i64,
    pub created: Option<chrono::DateTime<chrono::Utc>>,
    pub key: String,
    pub mime: String,
}

#[async_trait::async_trait]
pub trait Catalog: Send + Sync {
    async fn upload_key(&self, hash: &str) -> Option<(i64, i64)>;
    async fn file(&self, access: Access, id: &str) -> Result<Option<File>, String>;
}

#[async_trait::async_trait]
pub trait Analyzer: Send + Sync {
    async fn analyze(&self, key: &str, metric: &str, x: &str, y: &str) -> std::io::Result<Vec<u8>>;
}

pub struct Delivery {
    pub catalog: Arc<dyn Catalog>,
    pub analyzer: Arc<dyn Analyzer>,
    pub storage: Option<Arc<onion_platform::storage::Storage>>,
    pub tenant: Arc<dyn TenantResolver>,
    pub jwt: JwtHelper,
    pub secret: String,
}

impl Delivery {
    pub async fn access(
        &self,
        token: &str,
        path: &str,
        query: &str,
    ) -> Result<Access, &'static str> {
        if signed(&self.secret, path, query, chrono::Utc::now().timestamp())? {
            return Ok(Access::Signed);
        }
        if token.is_empty() {
            return Ok(Access::PublicOrTenant(None));
        }
        let hash = format!("{:x}", Sha256::digest(token));
        let principal = self.catalog.upload_key(&hash).await.or_else(|| {
            let claims = self.jwt.validate_token(token).ok()?;
            let business = match claims.get("business_id") {
                None | Some(serde_json::Value::Null) => 0,
                Some(value) => value.as_i64()?,
            };
            Some((claims.get("user_id")?.as_i64()?, business))
        });
        let business = match principal {
            Some((user, business)) if user > 0 => self
                .tenant
                .resolve_business_id(business, user)
                .await
                .ok()
                .filter(|id| *id > 0),
            _ => None,
        };
        Ok(Access::PublicOrTenant(business))
    }

    pub async fn analyze(
        &self,
        access: Access,
        id: &str,
        metric: &str,
        x: &str,
        y: &str,
    ) -> Result<Vec<u8>, AnalysisError> {
        if !METRICS.contains(&metric) {
            return Err(AnalysisError::UnknownMetric);
        }
        let file = self
            .catalog
            .file(access, id)
            .await
            .map_err(|_| AnalysisError::Missing)?
            .ok_or(AnalysisError::Missing)?;
        let mime = file.mime.trim().to_ascii_lowercase();
        if !mime
            .strip_prefix("image/")
            .is_some_and(|format| INPUTS.contains(&format))
        {
            return Err(AnalysisError::NotImage);
        }
        self.analyzer
            .analyze(&file.key, metric, x, y)
            .await
            .map_err(|_| AnalysisError::Failed)
    }
}

pub enum AnalysisError {
    UnknownMetric,
    Missing,
    NotImage,
    Failed,
}
