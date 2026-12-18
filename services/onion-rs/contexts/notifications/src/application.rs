use crate::domain::{supported_language, ProfileError, UNSUBSCRIBE_LINK_LIFETIME};
use chrono::{DateTime, Utc};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait ProfileStore: Send + Sync {
    async fn language(&self, user: i64) -> Result<Option<String>, ProfileError>;
    async fn save(&self, user: i64, language: &str) -> Result<(), ProfileError>;
}

#[derive(Clone)]
pub struct Profiles {
    store: Arc<dyn ProfileStore>,
    pub(crate) push_key: String,
}

impl Profiles {
    pub fn new(store: Arc<dyn ProfileStore>, push_key: String) -> Self {
        Self { store, push_key }
    }
    pub async fn language(&self, user: i64) -> Result<String, ProfileError> {
        Ok(self
            .store
            .language(user)
            .await?
            .filter(|value| supported_language(value))
            .unwrap_or_else(|| "en".into()))
    }
    pub async fn set_language(&self, user: i64, language: &str) -> Result<(), ProfileError> {
        if !supported_language(language) {
            return Err(ProfileError::UnknownLanguage);
        }
        self.store.save(user, language).await
    }
}

#[async_trait::async_trait]
pub trait UnsubscribeLinks: Send + Sync {
    async fn delete_before(&self, cutoff: DateTime<Utc>) -> Result<(), String>;
}

pub async fn clean_unsubscribe_links(
    store: &dyn UnsubscribeLinks,
    now: DateTime<Utc>,
) -> Result<(), String> {
    store.delete_before(now - UNSUBSCRIBE_LINK_LIFETIME).await
}
