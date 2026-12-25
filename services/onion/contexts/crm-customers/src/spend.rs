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

/// Counts a sale once per event, net of refunds already given. Foreign currency sales count as a
/// visit only. A guest's own menu order was counted, or declined, at checkout.
async fn count(pool: &MySqlPool, event: &Event) -> sqlx::Result<bool> {
    let (b, order) = (event.business_id, event.subject_id);
    let mut tx = pool.begin().await?;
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
    let sale = sqlx::query_as::<_, (i64, i64, String, String)>(
        "SELECT c.id,c.owner_id,o.order_number,CAST(IF(COALESCE(NULLIF(UPPER(TRIM(l.currency)),''),k.currency)=k.currency,
            GREATEST(COALESCE(o.total,0)-COALESCE((SELECT SUM(r.amount) FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id),0),0),0) AS CHAR)
        FROM pos_orders o
        JOIN (SELECT id,COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') currency FROM businesses WHERE id=?) k ON k.id=o.business_id
        JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        LEFT JOIN pos_locations l ON l.business_id=o.business_id AND l.id=o.location_id
        WHERE o.business_id=? AND o.id=? AND COALESCE(o.customer_phone,'')<>COALESCE(NULLIF(c.phone,''),'-')",
    )
    .bind(b)
    .bind(b)
    .bind(order)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((customer, owner, number, amount)) = &sale {
        // Capped, so a customer at the column's limit never blocks the other subscribers.
        sqlx::query("UPDATE crm_customers SET total_spent=LEAST(COALESCE(total_spent,0)+?,99999999.99),visit_count=COALESCE(visit_count,0)+1,last_visit_at=NOW()
            WHERE business_id=? AND id=?").bind(amount).bind(b).bind(customer).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata)
            VALUES(?,?,?,'purchase',?,JSON_OBJECT('order_id',?,'amount',CAST(? AS DECIMAL(18,2))))")
            .bind(owner).bind(b).bind(customer).bind(number).bind(order).bind(amount).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(sale.is_some())
}
