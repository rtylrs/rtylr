use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::CheckoutCreateInput;

#[async_trait]
pub trait CheckoutRepository: Send + Sync {
    async fn create(
        &self,
        business_id: i64,
        owner_id: i64,
        input: &CheckoutCreateInput,
    ) -> Result<i64, String>;
    async fn complete(&self, business_id: i64, id: i64, owner_id: i64) -> Result<(), String>;
}

#[async_trait]
pub trait StoreCheckoutTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct StoreCheckoutService {
    repository: Arc<dyn CheckoutRepository>,
    tenant: Arc<dyn StoreCheckoutTenantResolver>,
}

impl StoreCheckoutService {
    pub fn new(
        repository: Arc<dyn CheckoutRepository>,
        tenant: Arc<dyn StoreCheckoutTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn create(
        &self,
        business_id: i64,
        owner_id: i64,
        input: &CheckoutCreateInput,
    ) -> Result<i64, String> {
        self.repository.create(business_id, owner_id, input).await
    }

    pub async fn complete(&self, business_id: i64, id: i64, owner_id: i64) -> Result<(), String> {
        self.repository.complete(business_id, id, owner_id).await
    }
}
