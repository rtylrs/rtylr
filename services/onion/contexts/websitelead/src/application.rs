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
    async fn create_lead(&self, input: &LeadInput) -> Result<i64, String>;
    async fn create_subscriber(&self, input: &SubscriberInput) -> Result<i64, String>;
}

/// Side-effect port for internal lead notifications and spreadsheet mirroring.
/// The HTTP response does not wait for these detached tasks, matching the legacy
/// service's fire-and-forget behavior.
pub trait LeadNotifier: Send + Sync {
    fn lead_submitted(&self, id: i64, input: LeadInput);
    fn subscriber_created(&self, id: i64, input: SubscriberInput);
}

#[derive(Debug, Default)]
pub struct NoopLeadNotifier;

impl LeadNotifier for NoopLeadNotifier {
    fn lead_submitted(&self, _id: i64, _input: LeadInput) {}
    fn subscriber_created(&self, _id: i64, _input: SubscriberInput) {}
}

pub struct WebsiteLeadService {
    repository: Arc<dyn LeadRepository>,
    notifier: Arc<dyn LeadNotifier>,
}

impl WebsiteLeadService {
    pub fn new(repository: Arc<dyn LeadRepository>, notifier: Arc<dyn LeadNotifier>) -> Self {
        Self {
            repository,
            notifier,
        }
    }

    pub async fn submit(&self, input: LeadInput) -> Result<i64, String> {
        let id = self.repository.create_lead(&input).await?;
        let notifier = self.notifier.clone();
        let notify_input = input.clone();
        tokio::spawn(async move {
            notifier.lead_submitted(id, notify_input);
        });
        Ok(id)
    }

    pub async fn subscribe(&self, input: SubscriberInput) -> Result<i64, String> {
        let id = self.repository.create_subscriber(&input).await?;
        let notifier = self.notifier.clone();
        let notify_input = input.clone();
        tokio::spawn(async move {
            notifier.subscriber_created(id, notify_input);
        });
        Ok(id)
    }
}
