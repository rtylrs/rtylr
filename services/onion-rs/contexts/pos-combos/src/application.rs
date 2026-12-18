use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Combo, ComboError, ComboInput};

#[async_trait]
pub trait ComboRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Combo>, ComboError>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ComboInput,
    ) -> Result<i64, ComboError>;
    async fn update(&self, business_id: i64, id: i64, input: &ComboInput)
        -> Result<(), ComboError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ComboError>;
}

#[async_trait]
pub trait CombosTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct CombosService {
    repository: Arc<dyn ComboRepository>,
    tenant: Arc<dyn CombosTenantResolver>,
}

impl CombosService {
    pub fn new(
        repository: Arc<dyn ComboRepository>,
        tenant: Arc<dyn CombosTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Combo>, ComboError> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ComboInput,
    ) -> Result<i64, ComboError> {
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ComboInput,
    ) -> Result<(), ComboError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), ComboError> {
        self.repository.delete(business_id, id).await
    }
}
