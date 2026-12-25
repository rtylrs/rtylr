use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{
    clean_reviewers, default_features, default_register_types, default_settings,
    known_register_type, normalize_profile, normalize_settings, valid_register_types, Author,
    FlagLimits, Reviewer, Settings, SettingsError, StoredFlagLimits, UpdateSettingsInput,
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
    async fn register_reviewers(&self, business_id: i64) -> Result<Vec<i64>, SettingsError>;
    async fn save_register_reviewers(
        &self,
        business_id: i64,
        author: Author,
        ids: &[i64],
    ) -> Result<(), SettingsError>;
    /// The base currency of the business, with its limits when it saved any.
    async fn flag_limits(
        &self,
        business_id: i64,
    ) -> Result<(String, Option<StoredFlagLimits>), SettingsError>;
    async fn save_flag_limits(
        &self,
        business_id: i64,
        author: Author,
        limits: &StoredFlagLimits,
    ) -> Result<(), SettingsError>;
    async fn get_settings(&self, business_id: i64) -> Result<Settings, SettingsError>;
    async fn upsert_settings(
        &self,
        settings: &Settings,
        author: Author,
    ) -> Result<(), SettingsError>;
}

/// The people of a business who may review flagged History lines.
#[async_trait]
pub trait ReviewerDirectory: Send + Sync {
    async fn approvers(&self, business_id: i64) -> Result<Vec<Reviewer>, String>;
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

    pub async fn register_reviewers(&self, business_id: i64) -> Result<Vec<i64>, SettingsError> {
        self.repository.register_reviewers(business_id).await
    }

    /// Saves the reviewers when every one of them is in `approvers`.
    pub async fn save_register_reviewers(
        &self,
        business_id: i64,
        author: Author,
        ids: Vec<i64>,
        approvers: &[Reviewer],
    ) -> Result<Vec<i64>, SettingsError> {
        let ids = clean_reviewers(ids, approvers)?;
        self.repository
            .save_register_reviewers(business_id, author, &ids)
            .await?;
        Ok(ids)
    }

    /// The limits in force, with the base currency the short close amount is in.
    pub async fn flag_limits(
        &self,
        business_id: i64,
    ) -> Result<(FlagLimits, String), SettingsError> {
        let (currency, stored) = self.repository.flag_limits(business_id).await?;
        Ok((FlagLimits::from_stored(stored, &currency), currency))
    }

    /// `currency` is the one the amount was entered in. It must still be the base.
    pub async fn save_flag_limits(
        &self,
        business_id: i64,
        author: Author,
        limits: &FlagLimits,
        currency: &str,
    ) -> Result<(), SettingsError> {
        let (base, _) = self.repository.flag_limits(business_id).await?;
        if !limits.valid() || !base.eq_ignore_ascii_case(currency.trim()) {
            return Err(SettingsError::InvalidFlagLimits);
        }
        self.repository
            .save_flag_limits(business_id, author, &limits.stored(&base))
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
