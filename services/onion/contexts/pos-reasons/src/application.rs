use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{self, List, ReasonError, SaveInput};

#[async_trait]
pub trait ReasonRepository: Send + Sync {
    async fn get(&self, business_id: i64, kind: &str) -> Result<List, ReasonError>;
    async fn save(&self, input: &SaveInput) -> Result<List, ReasonError>;
}

pub struct ReasonsService {
    repository: Arc<dyn ReasonRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl ReasonsService {
    pub fn new(repository: Arc<dyn ReasonRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get(&self, business_id: i64, kind: &str) -> Result<List, ReasonError> {
        if !domain::known_kind(kind) {
            return Err(ReasonError::UnknownKind);
        }
        self.repository.get(business_id, kind).await
    }

    pub async fn save(&self, input: SaveInput) -> Result<List, ReasonError> {
        let reasons = domain::normalize(&input.kind, &input.reasons)?;
        let input = SaveInput { reasons, ..input };
        self.repository.save(&input).await
    }
}
