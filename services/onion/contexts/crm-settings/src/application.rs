use onion_platform::tenant::TenantResolver;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{effective_timezone, is_chosen, Settings, SettingsInput};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, business_id: i64) -> Result<Settings, String>;
    async fn upsert(&self, input: &SettingsInput) -> Result<(), String>;
    async fn business_timezone(&self, business_id: i64) -> Result<String, String>;
}

pub struct CrmSettingsService {
    repository: Arc<dyn SettingsRepository>,
    tenant: Arc<dyn TenantResolver>,
}

impl CrmSettingsService {
    pub fn new(repository: Arc<dyn SettingsRepository>, tenant: Arc<dyn TenantResolver>) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get(&self, business_id: i64) -> Result<Settings, String> {
        let mut settings = self.repository.get(business_id).await?;
        if !is_chosen(&settings.timezone) {
            let business = self.repository.business_timezone(business_id).await?;
            settings.timezone = effective_timezone(&settings.timezone, &business);
        }
        Ok(settings)
    }

    pub async fn upsert(&self, input: &SettingsInput) -> Result<(), String> {
        self.repository.upsert(input).await
    }
}
