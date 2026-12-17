use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Resource, ResourceInput};

#[async_trait]
pub trait ResourceRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Resource>, String>;
    async fn create(&self, business_id: i64, input: &ResourceInput) -> Result<i64, String>;
    async fn update(&self, business_id: i64, id: i64, input: &ResourceInput) -> Result<(), String>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String>;
}

#[async_trait]
pub trait BookingResourcesTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct BookingResourcesService {
    repository: Arc<dyn ResourceRepository>,
    tenant: Arc<dyn BookingResourcesTenantResolver>,
}

impl BookingResourcesService {
    pub fn new(
        repository: Arc<dyn ResourceRepository>,
        tenant: Arc<dyn BookingResourcesTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Resource>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(&self, business_id: i64, input: &ResourceInput) -> Result<i64, String> {
        self.repository.create(business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ResourceInput,
    ) -> Result<(), String> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete(business_id, id).await
    }
}
