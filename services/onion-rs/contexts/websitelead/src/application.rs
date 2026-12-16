use std::sync::Arc;

use async_trait::async_trait;

use crate::domain::{LeadInput, SubscriberInput};

#[async_trait]
pub trait LeadRepository: Send + Sync {
    async fn create_lead(&self, input: &LeadInput) -> Result<i64, String>;
    async fn create_subscriber(&self, input: &SubscriberInput) -> Result<i64, String>;
}

/// Side-effect port for internal lead notifications and spreadsheet mirroring.
/// The HTTP response does not wait for these detached tasks, matching the Go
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
