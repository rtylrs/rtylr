use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{Theme, ThemeInput};

#[async_trait]
pub trait ThemeRepository: Send + Sync {
    async fn list(&self, business_id: i64) -> Result<Vec<Theme>, String>;
    async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &ThemeInput,
    ) -> Result<i64, String>;
    async fn update(&self, business_id: i64, id: i64, input: &ThemeInput) -> Result<(), String>;
}

#[async_trait]
pub trait StoreThemesTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct StoreThemesService {
    repository: Arc<dyn ThemeRepository>,
    tenant: Arc<dyn StoreThemesTenantResolver>,
}

impl StoreThemesService {
    pub fn new(
        repository: Arc<dyn ThemeRepository>,
        tenant: Arc<dyn StoreThemesTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn list(&self, business_id: i64) -> Result<Vec<Theme>, String> {
        self.repository.list(business_id).await
    }

    pub async fn create(
        &self,
        creator_id: i64,
        business_id: i64,
        input: &ThemeInput,
    ) -> Result<i64, String> {
        self.repository.create(creator_id, business_id, input).await
    }

    pub async fn update(
        &self,
        business_id: i64,
        id: i64,
        input: &ThemeInput,
    ) -> Result<(), String> {
        self.repository.update(business_id, id, input).await
    }
}
