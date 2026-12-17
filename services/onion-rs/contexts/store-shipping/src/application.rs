use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{ShippingMethod, ShippingMethodInput};

#[async_trait]
pub trait ShippingMethodRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<ShippingMethod>, String>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ShippingMethodInput,
    ) -> Result<i64, String>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ShippingMethodInput,
    ) -> Result<(), String>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), String>;
}

#[async_trait]
pub trait StoreShippingTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct StoreShippingService {
    repository: Arc<dyn ShippingMethodRepository>,
    tenant: Arc<dyn StoreShippingTenantResolver>,
}

impl StoreShippingService {
    pub fn new(
        repository: Arc<dyn ShippingMethodRepository>,
        tenant: Arc<dyn StoreShippingTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<ShippingMethod>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ShippingMethodInput,
    ) -> Result<i64, String> {
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ShippingMethodInput,
    ) -> Result<(), String> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), String> {
        self.repository.delete(business_id, id).await
    }
}
