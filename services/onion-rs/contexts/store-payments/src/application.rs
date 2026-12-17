use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{PaymentMethod, PaymentMethodInput};

#[async_trait]
pub trait PaymentMethodRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<PaymentMethod>, String>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &PaymentMethodInput,
    ) -> Result<i64, String>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &PaymentMethodInput,
    ) -> Result<(), String>;
}

#[async_trait]
pub trait StorePaymentsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct StorePaymentsService {
    repository: Arc<dyn PaymentMethodRepository>,
    tenant: Arc<dyn StorePaymentsTenantResolver>,
}

impl StorePaymentsService {
    pub fn new(
        repository: Arc<dyn PaymentMethodRepository>,
        tenant: Arc<dyn StorePaymentsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<PaymentMethod>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &PaymentMethodInput,
    ) -> Result<i64, String> {
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &PaymentMethodInput,
    ) -> Result<(), String> {
        self.repository.update(business_id, id, input).await
    }
}
