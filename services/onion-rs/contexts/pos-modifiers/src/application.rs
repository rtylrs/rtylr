use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Modifier, ModifierError, ModifierInput};

#[async_trait]
pub trait ModifierRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Modifier>, ModifierError>;
    async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ModifierInput,
    ) -> Result<i64, ModifierError>;
    async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ModifierInput,
    ) -> Result<(), ModifierError>;
    async fn delete(&self, business_id: i64, id: i64) -> Result<(), ModifierError>;
}

#[async_trait]
pub trait ModifiersTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct ModifiersService {
    repository: Arc<dyn ModifierRepository>,
    tenant: Arc<dyn ModifiersTenantResolver>,
}

impl ModifiersService {
    pub fn new(
        repository: Arc<dyn ModifierRepository>,
        tenant: Arc<dyn ModifiersTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Modifier>, ModifierError> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        owner_id: i64,
        business_id: i64,
        input: &ModifierInput,
    ) -> Result<i64, ModifierError> {
        if input.name.is_empty() {
            return Err(ModifierError::Other(
                "modifier name is required".to_string(),
            ));
        }
        self.repository.create(owner_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ModifierInput,
    ) -> Result<(), ModifierError> {
        self.repository.update(business_id, id, input).await
    }

    pub async fn delete(&self, business_id: i64, id: i64) -> Result<(), ModifierError> {
        self.repository.delete(business_id, id).await
    }
}
