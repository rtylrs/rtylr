use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::UserSettings;

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get_user_settings(&self, user_id: i64) -> Result<UserSettings, String>;
    async fn upsert_user_settings(&self, settings: &UserSettings) -> Result<(), String>;
}

#[async_trait]
pub trait FlowSettingsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct FlowSettingsService {
    repository: Arc<dyn SettingsRepository>,
    tenant: Arc<dyn FlowSettingsTenantResolver>,
}

impl FlowSettingsService {
    pub fn new(
        repository: Arc<dyn SettingsRepository>,
        tenant: Arc<dyn FlowSettingsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn get_user_settings(&self, user_id: i64) -> Result<UserSettings, String> {
        self.repository.get_user_settings(user_id).await
    }

    pub async fn update_user_settings(&self, settings: &UserSettings) -> Result<(), String> {
        self.repository.upsert_user_settings(settings).await
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }
}
