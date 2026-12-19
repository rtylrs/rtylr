//! Inventory consumers for platform POS order facts.

use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::MySqlPool;
use std::sync::Arc;

pub struct InventorySubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl InventorySubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for InventorySubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        let refund = match event.event_type.as_str() {
            "pos_order_paid" => false,
            "pos_order_refunded" => true,
            _ => return Ok(()),
        };
        if event.subject_type != "pos_order" {
            return Err(format!(
                "POS order inventory event \"{}\" has unexpected subject type \"{}\"",
                event.event_type, event.subject_type
            ));
        }
        if event.business_id <= 0 || event.subject_id <= 0 {
            return Err(
                "order inventory event requires positive business and subject ids".to_string(),
            );
        }
        let mut tx = self.pool.begin().await.map_err(|error| error.to_string())?;
        onion_erp_stock_transfers::infrastructure::pos::apply_payload(
            &mut tx,
            event.business_id,
            event.subject_id,
            &event.payload,
            refund,
        )
        .await
        .map_err(|error| {
            format!(
                "decode POS order inventory event \"{}\": {error}",
                event.event_type
            )
        })?;
        tx.commit().await.map_err(|error| error.to_string())?;
        self.backplane
            .invalidate(&[
                format!("cache:product:{}:*", event.business_id),
                format!("cache:menu:{}:*", event.business_id),
            ])
            .await;
        Ok(())
    }
}
