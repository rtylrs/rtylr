use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::{StoreCategory, StoreCategoryError, StoreCategoryInput};

#[async_trait]
pub trait StoreCategoryRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<StoreCategory>, StoreCategoryError>;
    async fn get_by_id(
        &self,
        business_id: i64,
        id: i64,
    ) -> Result<StoreCategory, StoreCategoryError>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreCategoryInput,
    ) -> Result<i64, StoreCategoryError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreCategoryInput,
    ) -> Result<(), StoreCategoryError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreCategoryError>;
}

pub struct StoreCategoriesService {
    repository: Arc<dyn StoreCategoryRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl StoreCategoriesService {
    pub fn new(
        repository: Arc<dyn StoreCategoryRepository>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<StoreCategory>, StoreCategoryError> {
        self.repository.list(business_id).await
    }

    async fn verify_parent(
        &self,
        business_id: i64,
        self_id: i64,
        parent_id: i64,
    ) -> Result<(), StoreCategoryError> {
        if parent_id == 0 {
            return Ok(());
        }
        if parent_id == self_id {
            return Err(StoreCategoryError::ParentNotFound);
        }
        self.repository
            .get_by_id(business_id, parent_id)
            .await
            .map(|_| ())
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &StoreCategoryInput,
    ) -> Result<i64, StoreCategoryError> {
        self.verify_parent(business_id, 0, input.parent_id).await?;
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StoreCategoryInput,
    ) -> Result<(), StoreCategoryError> {
        self.verify_parent(business_id, id, input.parent_id).await?;
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), StoreCategoryError> {
        self.repository.delete(business_id, id).await
    }
}
