use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    default_features, default_settings, normalize_profile, normalize_settings, Settings,
    SettingsError, UpdateSettingsInput,
};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn get_settings(&self, business_id: i64) -> Result<Settings, SettingsError>;
    async fn upsert_settings(&self, settings: &Settings) -> Result<(), SettingsError>;
}

pub struct PosSettingsService {
    repository: Arc<dyn SettingsRepository>,
}

impl PosSettingsService {
    pub fn new(repository: Arc<dyn SettingsRepository>) -> Self {
        Self { repository }
    }

    pub async fn get_settings(&self, business_id: i64) -> Result<Settings, SettingsError> {
        match self.repository.get_settings(business_id).await {
            Ok(settings) => Ok(settings),
            Err(SettingsError::NotFound) => Ok(default_settings(business_id)),
            Err(error) => Err(error),
        }
    }

    pub async fn update_settings(
        &self,
        input: UpdateSettingsInput,
    ) -> Result<Settings, SettingsError> {
        let features = if !input.has_features {
            default_features(&normalize_profile(&input.profile))
        } else {
            input.features
        };
        let settings = normalize_settings(Settings {
            id: 0,
            business_id: input.business_id,
            profile: input.profile,
            theme: input.theme,
            features,
            receipt_footer: input.receipt_footer,
            created_at: None,
            updated_at: None,
        });
        self.repository.upsert_settings(&settings).await?;
        self.get_settings(input.business_id).await
    }
}
