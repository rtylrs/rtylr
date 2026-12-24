use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    default_features, default_register_types, default_settings, known_register_type,
    normalize_profile, normalize_settings, valid_register_types, Author, Settings, SettingsError,
    UpdateSettingsInput,
};

#[async_trait]
pub trait SettingsRepository: Send + Sync {
    async fn register_types(&self, business_id: i64) -> Result<Option<Vec<String>>, SettingsError>;
    async fn save_register_types(
        &self,
        business_id: i64,
        author: Author,
        ids: &[String],
    ) -> Result<(), SettingsError>;
    async fn tab_term_days(&self, business_id: i64) -> Result<Option<u16>, SettingsError>;
    async fn save_tab_term_days(
        &self,
        business_id: i64,
        author: Author,
        days: u16,
    ) -> Result<(), SettingsError>;
    async fn get_settings(&self, business_id: i64) -> Result<Settings, SettingsError>;
    async fn upsert_settings(
        &self,
        settings: &Settings,
        author: Author,
    ) -> Result<(), SettingsError>;
}

pub struct PosSettingsService {
    repository: Arc<dyn SettingsRepository>,
}

impl PosSettingsService {
    pub fn new(repository: Arc<dyn SettingsRepository>) -> Self {
        Self { repository }
    }

    pub async fn register_types(&self, business_id: i64) -> Result<Vec<String>, SettingsError> {
        let mut ids = self
            .repository
            .register_types(business_id)
            .await?
            .unwrap_or_else(default_register_types);
        let mut seen = HashSet::new();
        ids.retain(|id| known_register_type(id) && seen.insert(id.clone()));
        Ok(ids)
    }

    pub async fn save_register_types(
        &self,
        business_id: i64,
        author: Author,
        ids: &[String],
    ) -> Result<(), SettingsError> {
        if !valid_register_types(ids) {
            return Err(SettingsError::InvalidRegisterTypes);
        }
        self.repository
            .save_register_types(business_id, author, ids)
            .await
    }

    pub async fn tab_term_days(&self, business_id: i64) -> Result<u16, SettingsError> {
        let days = self
            .repository
            .tab_term_days(business_id)
            .await?
            .unwrap_or(30);
        if days > 365 {
            return Err(SettingsError::Other("Invalid stored tab terms".into()));
        }
        Ok(days)
    }

    pub async fn save_tab_term_days(
        &self,
        business_id: i64,
        author: Author,
        days: u16,
    ) -> Result<(), SettingsError> {
        if days > 365 {
            return Err(SettingsError::InvalidTabTerms);
        }
        self.repository
            .save_tab_term_days(business_id, author, days)
            .await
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
        author: Author,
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
        self.repository.upsert_settings(&settings, author).await?;
        self.get_settings(input.business_id).await
    }
}
