use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Review, ReviewError, ReviewInput};

#[async_trait]
pub trait ReviewRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Review>, ReviewError>;
    async fn create(&self, business_id: i64, input: &ReviewInput) -> Result<i64, ReviewError>;
}

#[async_trait]
pub trait ReviewsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct ReviewsService {
    repository: Arc<dyn ReviewRepository>,
    tenant: Arc<dyn ReviewsTenantResolver>,
}

impl ReviewsService {
    pub fn new(
        repository: Arc<dyn ReviewRepository>,
        tenant: Arc<dyn ReviewsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Review>, ReviewError> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, business_id: i64, input: &ReviewInput) -> Result<i64, ReviewError> {
        self.repository.create(business_id, input).await
    }
}
