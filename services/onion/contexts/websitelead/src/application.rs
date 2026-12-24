use std::sync::Arc;

use async_trait::async_trait;
use onion_platform::email::ContactError;

use crate::domain::{LeadInput, SubscriberInput};

#[async_trait]
pub trait SubscriberStore: Send + Sync {
    async fn pending(&self, attempts: i32, limit: i32) -> Result<Vec<(i64, String)>, String>;
    async fn synced(&self, id: i64, contact: &str) -> Result<(), String>;
    async fn failed(&self, id: i64, reason: &str) -> Result<(), String>;
}

#[async_trait]
pub trait Audience: Send + Sync {
    async fn subscribe(&self, audience: &str, email: &str) -> Result<String, ContactError>;
}

pub async fn sync_audience(
    store: &dyn SubscriberStore,
    provider: &dyn Audience,
    audience: &str,
) -> Result<(), String> {
    if audience.is_empty() {
        return Ok(());
    }
    for (id, email) in store.pending(5, 200).await? {
        match provider.subscribe(audience, &email).await {
            Ok(contact) => store.synced(id, &contact).await?,
            Err(ContactError::Credentials) => {
                return Err("newsletter audience credentials unavailable or unauthorized".into())
            }
            Err(ContactError::Rejected(reason)) => store.failed(id, &reason).await?,
        }
    }
    Ok(())
}

#[async_trait]
pub trait LeadRepository: Send + Sync {
    /// Saves the lead together with its request for a team alert. A repeated
    /// `submission_key` returns the lead already saved under it.
    async fn create_lead(
        &self,
        input: &LeadInput,
        submission_key: Option<&str>,
    ) -> Result<i64, String>;
    async fn create_subscriber(&self, input: &SubscriberInput) -> Result<i64, String>;
}

pub struct WebsiteLeadService {
    repository: Arc<dyn LeadRepository>,
}

impl WebsiteLeadService {
    pub fn new(repository: Arc<dyn LeadRepository>) -> Self {
        Self { repository }
    }

    pub async fn submit(
        &self,
        input: LeadInput,
        submission_key: Option<&str>,
    ) -> Result<i64, String> {
        self.repository.create_lead(&input, submission_key).await
    }

    pub async fn subscribe(&self, input: SubscriberInput) -> Result<i64, String> {
        self.repository.create_subscriber(&input).await
    }
}
