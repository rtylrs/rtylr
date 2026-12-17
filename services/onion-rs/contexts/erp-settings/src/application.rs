use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{validate_input, Settings, SettingsInput};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get(&self, business_id: i64) -> Result<Option<Settings>, String>;
    async fn upsert(&self, input: &SettingsInput) -> Result<(), String>;
}

#[async_trait]
pub trait ErpSettingsTenantResolver: Send + Sync {
    async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String>;
}

pub struct ErpSettingsService {
    repository: Arc<dyn SettingsRepository>,
    tenant: Arc<dyn ErpSettingsTenantResolver>,
}

impl ErpSettingsService {
    pub fn new(
        repository: Arc<dyn SettingsRepository>,
        tenant: Arc<dyn ErpSettingsTenantResolver>,
    ) -> Self {
        Self { repository, tenant }
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        self.tenant.resolve_business_id(business_id, user_id).await
    }

    pub async fn get_settings(&self, business_id: i64) -> Result<Settings, String> {
        if business_id <= 0 {
            return Err("business_id must be greater than 0".to_string());
        }
        match self.repository.get(business_id).await? {
            Some(settings) => Ok(settings),
            None => Ok(Settings::default_for(business_id)),
        }
    }

    pub async fn update_settings(&self, input: &SettingsInput) -> Result<Settings, String> {
        validate_input(input).map_err(|error| error.to_string())?;
        self.repository.upsert(input).await?;
        self.get_settings(input.business_id).await
    }
}
