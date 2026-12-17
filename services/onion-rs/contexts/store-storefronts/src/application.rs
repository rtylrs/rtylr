use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Storefront, StorefrontError, StorefrontInput};

#[async_trait]
pub trait StorefrontRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Storefront>, StorefrontError>;
    async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &StorefrontInput,
    ) -> Result<i64, StorefrontError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StorefrontInput,
    ) -> Result<(), StorefrontError>;
    async fn theme_belongs_to_owner(
        &self,
        business_id: i64,
        theme_id: i64,
    ) -> Result<bool, StorefrontError>;
}

#[async_trait]
pub trait StorefrontsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct StorefrontsService {
    repository: Arc<dyn StorefrontRepository>,
    tenant: Arc<dyn StorefrontsTenantResolver>,
}

impl StorefrontsService {
    pub fn new(
        repository: Arc<dyn StorefrontRepository>,
        tenant: Arc<dyn StorefrontsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Storefront>, StorefrontError> {
        self.repository.list(business_id).await
    }

    async fn verify_theme_ownership(
        &self,
        business_id: i64,
        theme_id: i64,
    ) -> Result<(), StorefrontError> {
        if theme_id == 0 {
            return Ok(());
        }
        if self
            .repository
            .theme_belongs_to_owner(business_id, theme_id)
            .await?
        {
            Ok(())
        } else {
            Err(StorefrontError::ThemeNotFound)
        }
    }

    pub async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &StorefrontInput,
    ) -> Result<i64, StorefrontError> {
        self.verify_theme_ownership(business_id, input.theme_id)
            .await?;
        self.repository.create(creator_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &StorefrontInput,
    ) -> Result<(), StorefrontError> {
        self.verify_theme_ownership(business_id, input.theme_id)
            .await?;
        self.repository.update(business_id, id, input).await
    }
}
