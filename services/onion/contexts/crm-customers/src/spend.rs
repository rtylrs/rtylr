//! Adds paid till sales to the customer's spend and visits.
use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::MySqlPool;
use std::sync::Arc;

#[cfg(test)]
mod tests;

pub struct CustomerSpendSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl CustomerSpendSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for CustomerSpendSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != "pos_order_paid" || event.subject_type != "pos_order" {
            return Ok(());
        }
        let counted = count(&self.pool, event)
            .await
            .map_err(|error| format!("count customer spend: {error}"))?;
        if counted {
            self.backplane
                .invalidate(&[
                    format!("cache:customer:{}:*", event.business_id),
                    format!("crm:dashboard:{}|domain=v2", event.business_id),
                ])
                .await;
        }
        Ok(())
    }
}

/// Counts a paid sale once per event for its customer, unless checkout did.
async fn count(pool: &MySqlPool, event: &Event) -> sqlx::Result<bool> {
    let (b, order) = (event.business_id, event.subject_id);
    let mut tx = onion_platform::database::begin_read_committed(pool).await?;
    // Refunds lock the order too, so each one is either netted off here or taken off afterwards.
    sqlx::query("SELECT id FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE")
        .bind(b)
        .bind(order)
        .fetch_optional(&mut *tx)
        .await?;
    let first = sqlx::query(
        "INSERT IGNORE INTO crm_customer_capture_events(event_id,business_id) VALUES(?,?)",
    )
    .bind(event.id)
    .bind(b)
    .execute(&mut *tx)
    .await?;
    if first.rows_affected() == 0 {
        return Ok(false);
    }
    // An order that checkout has not counted, but with the customer's own phone, is a guest who
    // declined, whose checkout is still being saved, or from before the purchase rows.
    let customer: Option<i64> = sqlx::query_scalar(
        "SELECT c.id FROM pos_orders o JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        WHERE o.business_id=? AND o.id=? AND TRIM(COALESCE(o.customer_phone,''))<>COALESCE(NULLIF(TRIM(c.phone),''),'-') FOR UPDATE OF c",
    )
    .bind(b)
    .bind(order)
    .fetch_optional(&mut *tx)
    .await?;
    let counted = match customer {
        Some(customer) => {
            onion_platform::customers::count_order(&mut tx, b, customer, order).await?
        }
        None => false,
    };
    tx.commit().await?;
    Ok(counted)
}
