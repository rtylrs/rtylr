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

/// The most that `crm_customers.total_spent` holds.
const CAP: &str = "9999999999999999.99";

/// Counts a sale once per event, net of refunds already given. Foreign currency sales count as a
/// visit only. A guest's own menu order was counted, or declined, at checkout.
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
    sqlx::query("SELECT c.id FROM pos_orders o JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        WHERE o.business_id=? AND o.id=? FOR UPDATE OF c")
        .bind(b)
        .bind(order)
        .fetch_optional(&mut *tx)
        .await?;
    // Checkout leaves a purchase row for what it counted. An order without one, but with the
    // customer's own phone, is a guest who declined, or older than those rows.
    let sale = sqlx::query_as::<_, (i64, i64, String, String)>(
        "SELECT c.id,c.owner_id,o.order_number,CAST(IF(COALESCE(NULLIF(UPPER(TRIM(l.currency)),''),k.currency)=k.currency,
            GREATEST(COALESCE(o.total,0)-COALESCE((SELECT SUM(r.amount) FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id),0),0),0) AS CHAR)
        FROM pos_orders o
        JOIN (SELECT id,COALESCE(NULLIF(UPPER(TRIM(currency)),''),'USD') currency FROM businesses WHERE id=?) k ON k.id=o.business_id
        JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        LEFT JOIN pos_locations l ON l.business_id=o.business_id AND l.id=o.location_id
        WHERE o.business_id=? AND o.id=? AND TRIM(COALESCE(o.customer_phone,''))<>COALESCE(NULLIF(TRIM(c.phone),''),'-')
        AND NOT EXISTS(SELECT 1 FROM crm_customer_timeline t WHERE t.business_id=c.business_id AND t.customer_id=c.id
            AND t.created_at>=COALESCE(o.created_at,t.created_at) AND t.type='purchase' AND t.metadata->'$.order_id'=o.id)",
    )
    .bind(b)
    .bind(b)
    .bind(order)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((customer, owner, number, amount)) = &sale {
        // Capped, so a customer at the column's limit never blocks the other subscribers. A
        // refund takes off no more than what was applied.
        let applied: String = sqlx::query_scalar("SELECT CAST(GREATEST(LEAST(COALESCE(total_spent,0)+CAST(? AS DECIMAL(18,2)),CAST(? AS DECIMAL(18,2)))-COALESCE(total_spent,0),0) AS CHAR)
            FROM crm_customers WHERE business_id=? AND id=?")
            .bind(amount).bind(CAP).bind(b).bind(customer).fetch_one(&mut *tx).await?;
        sqlx::query("UPDATE crm_customers SET total_spent=COALESCE(total_spent,0)+CAST(? AS DECIMAL(18,2)),visit_count=COALESCE(visit_count,0)+1,last_visit_at=NOW()
            WHERE business_id=? AND id=?").bind(&applied).bind(b).bind(customer).execute(&mut *tx).await?;
        sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata)
            VALUES(?,?,?,'purchase',?,JSON_OBJECT('order_id',?,'amount',CAST(? AS DECIMAL(18,2)),'applied',CAST(? AS DECIMAL(18,2))))")
            .bind(owner).bind(b).bind(customer).bind(number).bind(order).bind(amount).bind(&applied).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(sale.is_some())
}
