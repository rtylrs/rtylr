use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::tenant::TenantResolver;

use crate::domain::{FinanceSettings, SettingsError, SettingsInput, Snapshot};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn snapshot(&self, business_id: i64) -> Result<Snapshot, SettingsError>;
    async fn save(
        &self,
        business_id: i64,
        actor_id: i64,
        input: &SettingsInput,
    ) -> Result<(), SettingsError>;
}

pub struct FinanceSettingsService {
    repository: Arc<dyn SettingsRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl FinanceSettingsService {
    pub fn new(repository: Arc<dyn SettingsRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn settings(&self, business_id: i64) -> Result<FinanceSettings, SettingsError> {
        Ok(self.repository.snapshot(business_id).await?.into())
    }

    pub async fn save(
        &self,
        business_id: i64,
        actor_id: i64,
        input: SettingsInput,
    ) -> Result<FinanceSettings, SettingsError> {
        let input = input.normalized()?;
        self.repository.save(business_id, actor_id, &input).await?;
        self.settings(business_id).await
    }
}
