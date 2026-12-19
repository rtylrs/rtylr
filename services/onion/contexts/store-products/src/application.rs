use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::{StoreProduct, StoreProductError, StoreProductInput};

#[async_trait]
pub trait StoreProductRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<StoreProduct>, StoreProductError>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreProductInput,
    ) -> Result<i64, StoreProductError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreProductInput,
    ) -> Result<(), StoreProductError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreProductError>;
}

pub struct StoreProductsService {
    repository: Arc<dyn StoreProductRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl StoreProductsService {
    pub fn new(
        repository: Arc<dyn StoreProductRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<StoreProduct>, StoreProductError> {
        self.repository.list(business_id).await
    }

    fn validate_product(input: &StoreProductInput) -> Result<(), StoreProductError> {
        if input.price < 0.0 || input.compare_at_price < 0.0 {
            return Err(StoreProductError::InvalidPrice);
        }
        Ok(())
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreProductInput,
    ) -> Result<i64, StoreProductError> {
        Self::validate_product(input)?;
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreProductInput,
    ) -> Result<(), StoreProductError> {
        Self::validate_product(input)?;
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreProductError> {
        self.repository.delete(business_id, id).await
    }
}
