use crate::domain::{signed, Access, INPUTS, METRICS};
use crate::transform::Transform;
use onion_platform::{auth::JwtHelper, tenant::TenantResolver};
use sha2::{Digest, Sha256};
use std::sync::Arc;

pub struct File {
    pub business: i64,
    pub uuid: String,
    pub name: String,
    pub size: i64,
    pub created: Option<chrono::DateTime<chrono::Utc>>,
    pub key: String,
    pub mime: String,
}

#[async_trait::async_trait]
pub trait Catalog: Send + Sync {
    async fn lookup(&self, file: &File, key: &str) -> Result<Option<String>, String>;
    async fn record(
        &self,
        file: &File,
        key: &str,
        path: &str,
        params: &Transform,
    ) -> Result<(), String>;
    async fn insert(&self, file: &File, public: bool) -> Result<(), String>;
    async fn upload_key(&self, hash: &str) -> Option<(i64, i64)>;
    async fn file(&self, access: Access, id: &str) -> Result<Option<File>, String>;
    async fn variants(&self, file: &File) -> Result<Vec<String>, String>;
    async fn remove_variants(&self, file: &File) -> Result<u64, String>;
}

#[async_trait::async_trait]
pub trait Analyzer: Send + Sync {
    async fn convert(&self, input: &[u8], params: &Transform) -> std::io::Result<Vec<u8>>;
    async fn transform(
        &self,
        source: &str,
        target: &str,
        params: &Transform,
    ) -> std::io::Result<()>;
    async fn analyze(&self, key: &str, metric: &str, x: &str, y: &str) -> std::io::Result<Vec<u8>>;
}

pub struct Delivery {
    pub transforms: TransformJobs,
    pub moderator: crate::moderation::Moderator,
    pub max_upload: usize,
    pub catalog: Arc<dyn Catalog>,
    pub analyzer: Arc<dyn Analyzer>,
    pub storage: Option<Arc<onion_platform::storage::Storage>>,
    pub tenant: Arc<dyn TenantResolver>,
    pub jwt: JwtHelper,
    pub secret: String,
    pub api_key: String,
    pub base_url: String,
    pub development: bool,
}

type Job = tokio::sync::watch::Receiver<Option<Result<String, String>>>;

#[derive(Default)]
pub struct TransformJobs(tokio::sync::Mutex<std::collections::HashMap<String, Job>>);

impl Delivery {
    pub async fn transformed(
        self: &Arc<Self>,
        file: File,
        params: Transform,
    ) -> Result<String, String> {
        let key = params.key(&file.uuid);
        if let Some(hit) = self.catalog.lookup(&file, &key).await? {
            return Ok(hit);
        }
        let mut jobs = self.transforms.0.lock().await;
        let mut receiver = jobs
            .entry(key.clone())
            .or_insert_with(|| {
                let (sender, receiver) = tokio::sync::watch::channel(None);
                let service = self.clone();
                // Generation outlives a disconnected request while other readers wait.
                tokio::spawn(async move {
                    let result = async {
                        if let Some(hit) = service.catalog.lookup(&file, &key).await? {
                            return Ok(hit);
                        }
                        let path =
                            format!("transformed/{}/{}.{}", file.uuid, key, params.extension());
                        service
                            .analyzer
                            .transform(&file.key, &path, &params)
                            .await
                            .map_err(|e| e.to_string())?;
                        service.catalog.record(&file, &key, &path, &params).await?;
                        Ok(path)
                    }
                    .await;
                    sender.send_replace(Some(result));
                    service.transforms.0.lock().await.remove(&key);
                });
                receiver
            })
            .clone();
        drop(jobs);
        let result = receiver
            .wait_for(Option::is_some)
            .await
            .map_err(|e| e.to_string())?
            .clone();
        result.ok_or("missing transformation result")?
    }
}

pub enum CredentialError {
    Unauthorized,
    Forbidden,
}
#[derive(Clone, Copy)]
pub enum Writer {
    Platform,
    Tenant(i64),
}

impl Writer {
    pub fn read(self) -> Access {
        match self {
            Self::Platform => Access::Signed,
            Self::Tenant(id) => Access::PublicOrTenant(Some(id)),
        }
    }
    pub fn owns(self, business: i64) -> bool {
        business > 0
            && match self {
                Self::Platform => true,
                Self::Tenant(id) => id == business,
            }
    }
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
        Ok(Access::PublicOrTenant(self.business(token).await.ok()))
    }

    pub async fn writer(&self, token: &str) -> Result<Writer, CredentialError> {
        use subtle::ConstantTimeEq;
        if token.is_empty() && self.api_key.is_empty() && self.development {
            return Err(CredentialError::Forbidden);
        }
        if !self.api_key.is_empty() && bool::from(self.api_key.as_bytes().ct_eq(token.as_bytes())) {
            return Ok(Writer::Platform);
        }
        self.business(token).await.map(Writer::Tenant)
    }

    async fn business(&self, token: &str) -> Result<i64, CredentialError> {
        if token.is_empty() {
            return Err(CredentialError::Unauthorized);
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
        business.ok_or(if principal.is_some() {
            CredentialError::Forbidden
        } else {
            CredentialError::Unauthorized
        })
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
