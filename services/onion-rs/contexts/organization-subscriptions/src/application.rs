use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use onion_platform::backplane::Backplane;
use onion_platform::paddle::{SubscriptionData, WebhookEvent};

use crate::domain;

#[async_trait]
pub trait SubscriptionRepository: Send + Sync {
    async fn apply_paddle_subscription_event(
        &self,
        event_id: &str,
        paddle_subscription_id: &str,
        occurred_at: DateTime<Utc>,
        fallback_business_id: i64,
        paddle_customer_id: &str,
        status: &str,
    ) -> Result<(bool, i64), String>;
}

pub struct SubscriptionsService {
    repository: Arc<dyn SubscriptionRepository>,
    backplane: Arc<Backplane>,
}

impl SubscriptionsService {
    pub fn new(repository: Arc<dyn SubscriptionRepository>, backplane: Arc<Backplane>) -> Self {
        Self {
            repository,
            backplane,
        }
    }

    pub async fn handle_paddle_webhook(
        &self,
        event: &WebhookEvent,
        data: &SubscriptionData,
    ) -> Result<(), String> {
        if event.event_id.is_empty() {
            return Err("paddle webhook event_id required".to_string());
        }
        if data.id.is_empty() {
            return Err("paddle subscription id required".to_string());
        }
        let Some(status) = domain::map_paddle_status(&data.status) else {
            return Ok(());
        };

        let mut fallback_business_id = 0_i64;
        if let Some(raw) = data
            .custom_data
            .get("business_id")
            .filter(|v| !v.is_empty())
        {
            let parsed = domain::scan_i64(raw);
            match parsed {
                Some(value) if value != 0 => fallback_business_id = value,
                _ => {
                    return Err(format!("invalid business_id in custom_data: {raw}"));
                }
            }
        }

        let (applied, business_id) = self
            .repository
            .apply_paddle_subscription_event(
                &event.event_id,
                &data.id,
                event.occurred_at,
                fallback_business_id,
                &data.customer_id,
                status,
            )
            .await?;
        if !applied {
            return Ok(());
        }
        self.backplane
            .invalidate(&[
                format!("cache:subscription:business:{business_id}"),
                format!("cache:subscription:business:{business_id}:*"),
                format!("cache:user:*:business:{business_id}:me"),
            ])
            .await;
        Ok(())
    }
}
