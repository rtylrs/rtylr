//! Finance invoice consumer for POS orders put on a customer's account.

use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::MySqlPool;
use std::sync::Arc;

pub async fn consume_account_charge(pool: &MySqlPool, event: &Event) -> Result<(), String> {
    if event.event_type != "pos_order_charged_to_account" {
        return Ok(());
    }
    if event.subject_type != "pos_order" || event.business_id <= 0 || event.subject_id <= 0 {
        return Err(format!(
            "POS account charge {} has an unexpected subject \"{}\" {}",
            event.id, event.subject_type, event.subject_id
        ));
    }
    onion_finance_quotes::infrastructure::pos::apply_charge_payload(
        pool,
        event.business_id,
        event.subject_id,
        &event.payload,
    )
    .await
    .map_err(|error| format!("decode POS account charge {}: {error}", event.id))
}

pub struct PosChargeSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl PosChargeSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for PosChargeSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        consume_account_charge(&self.pool, event).await?;
        if event.event_type == "pos_order_charged_to_account" {
            self.backplane
                .invalidate(&[format!("cache:invoices:{}:*", event.business_id)])
                .await;
        }
        Ok(())
    }
}
