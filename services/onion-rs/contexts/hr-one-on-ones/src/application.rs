use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{OneOnOne, OneOnOneError, OneOnOneInput};

#[async_trait]
pub trait OneOnOneRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<OneOnOne>, OneOnOneError>;
    async fn create(&self, business_id: i64, input: &OneOnOneInput) -> Result<i64, OneOnOneError>;
}

#[async_trait]
pub trait OneOnOnesTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct OneOnOnesService {
    repository: Arc<dyn OneOnOneRepository>,
    tenant: Arc<dyn OneOnOnesTenantResolver>,
}

impl OneOnOnesService {
    pub fn new(
        repository: Arc<dyn OneOnOneRepository>,
        tenant: Arc<dyn OneOnOnesTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<OneOnOne>, OneOnOneError> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        input: &OneOnOneInput,
    ) -> Result<i64, OneOnOneError> {
        self.repository.create(business_id, input).await
    }
}
