//! Webhook event fan-out, delivery queue and dead-delivery notifications.

use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::{MySql, MySqlPool, QueryBuilder};
use std::sync::Arc;

pub mod notifier;
pub mod sender;
#[cfg(test)]
mod tests;

pub const DELIVER_JOB_NAME: &str = "webhooks.deliver_due";
pub const DELIVER_SCHEDULE_ENV: &str = "WEBHOOKS_DELIVER_DUE_SCHEDULE";
pub const DELIVER_DEFAULT_SCHEDULE: &str = "* * * * *";
pub const NOTIFY_DEAD_JOB_NAME: &str = "webhooks.notify_dead_deliveries";
pub const NOTIFY_DEAD_SCHEDULE_ENV: &str = "WEBHOOKS_NOTIFY_DEAD_SCHEDULE";
pub const NOTIFY_DEAD_DEFAULT_SCHEDULE: &str = "0 * * * *";

/// Enqueues one delivery per active, subscribed registration of the event's
/// business. The unique target key makes retries after a partial fan-out
/// harmless.
pub async fn dispatch_event(pool: &MySqlPool, event: &Event) -> Result<(), String> {
    let webhook_ids = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM hub_webhooks \
         WHERE business_id = ? AND is_active = TRUE \
           AND JSON_CONTAINS(events, JSON_QUOTE(?))",
    )
    .bind(event.business_id)
    .bind(&event.event_type)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    if webhook_ids.is_empty() {
        return Ok(());
    }
    let mut insert = QueryBuilder::<MySql>::new(
        "INSERT INTO webhook_deliveries (business_id, webhook_id, event_id) ",
    );
    insert.push_values(webhook_ids, |mut row, webhook_id| {
        row.push_bind(event.business_id)
            .push_bind(webhook_id)
            .push_bind(event.id);
    });
    insert
        .push(" ON DUPLICATE KEY UPDATE id = id")
        .build()
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub struct WebhooksSubscriber {
    pool: MySqlPool,
}

impl WebhooksSubscriber {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for WebhooksSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        dispatch_event(&self.pool, event).await
    }
}

pub struct Webhooks {
    pool: MySqlPool,
}

impl Webhooks {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn deliver_due(&self) -> Result<(), String> {
        sender::process_due(&self.pool).await
    }

    pub async fn notify_dead_deliveries(&self) -> Result<(), String> {
        notifier::notify_failing(&self.pool).await
    }
}

/// Convenience alias for the shared service value.
pub fn service(pool: MySqlPool) -> Arc<Webhooks> {
    Arc::new(Webhooks::new(pool))
}
