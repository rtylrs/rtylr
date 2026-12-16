use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{InvalidSlaHours, Settings, SettingsInput};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, business_id: i64) -> Result<Settings, String>;
    async fn upsert(&self, input: &SettingsInput) -> Result<(), String>;
}

#[async_trait]
pub trait SettingsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct SupportSettingsService {
    repository: Arc<dyn SettingsRepository>,
    tenant: Arc<dyn SettingsTenantResolver>,
}

impl SupportSettingsService {
    pub fn new(
        repository: Arc<dyn SettingsRepository>,
        tenant: Arc<dyn SettingsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get(&self, business_id: i64) -> Result<Settings, String> {
        self.repository.get(business_id).await
    }

    pub async fn upsert(&self, input: &SettingsInput) -> Result<(), InvalidSlaHours> {
        if input.sla_hours <= 0 || input.sla_hours > 1000 {
            return Err(InvalidSlaHours);
        }
        self.repository
            .upsert(input)
            .await
            .map_err(|_| InvalidSlaHours)?;
        Ok(())
    }
}
