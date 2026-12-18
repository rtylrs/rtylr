use crate::domain::{supported_language, ProfileError, UNSUBSCRIBE_LINK_LIFETIME};
use crate::domain::{Change, InboxError, Recipient};
use chrono::{DateTime, Utc};
use onion_platform::backplane::Backplane;
use onion_platform::{auth::AuthUser, tenant::TenantResolver};
use std::sync::Arc;

#[async_trait::async_trait]
pub trait InboxStore: Send + Sync {
    async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError>;
}

#[derive(Clone)]
pub struct Inbox {
    store: Arc<dyn InboxStore>,
    tenant: Arc<dyn TenantResolver>,
    backplane: Arc<Backplane>,
}

impl Inbox {
    pub fn new(
        store: Arc<dyn InboxStore>,
        tenant: Arc<dyn TenantResolver>,
        backplane: Arc<Backplane>,
    ) -> Self {
        Self {
            store,
            tenant,
            backplane,
        }
    }
    pub async fn recipient(&self, user: &AuthUser) -> Result<Recipient, String> {
        let business = self
            .tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await?;
        Ok(Recipient {
            business,
            user: user.user_id,
        })
    }
    pub async fn apply(&self, recipient: Recipient, change: Change) -> Result<u64, InboxError> {
        let publish = match change {
            Change::Pause { .. } => return self.store.apply(recipient, change).await,
            Change::Read(_) | Change::ReadAll | Change::ReadAllForApp(_) => false,
            Change::Bulk(..) | Change::Snooze(..) | Change::Done(_) => true,
        };
        let changed = self.store.apply(recipient, change).await?;
        let Recipient { business, user } = recipient;
        self.backplane
            .invalidate(&[
                format!("cache:user:{user}:*"),
                format!("cache:notifications:{business}:user:{user}*"),
            ])
            .await;
        if publish {
            self.backplane.notification_updated(user).await;
        }
        Ok(changed)
    }
}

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
