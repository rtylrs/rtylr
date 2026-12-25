//! Takes till refunds off a customer's spend. Paid sales are added by the worker.
use sqlx::MySqlConnection;

/// Takes a saved refund off the customer's spend, up to what the sale added there. The caller
/// holds the lock on the order.
pub(super) async fn take_back(
    tx: &mut MySqlConnection,
    b: i64,
    order: i64,
    amount: &str,
) -> sqlx::Result<()> {
    let customer: Option<i64> = sqlx::query_scalar("SELECT c.id FROM pos_orders o JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        WHERE o.business_id=? AND o.id=? FOR UPDATE OF c")
        .bind(b).bind(order).fetch_optional(&mut *tx).await?;
    let Some(customer) = customer else {
        return Ok(());
    };
    // What the rest of the sale was worth before and after this refund. Customers merged into
    // one can have two rows for a sale, and rows from before `applied` were added in full.
    let off: Option<String> = sqlx::query_scalar("SELECT CAST(LEAST(a.added,GREATEST(p.total-p.prior,0))-LEAST(a.added,GREATEST(p.total-p.prior-p.refund,0)) AS CHAR)
        FROM (SELECT COALESCE(o.total,0) total,CAST(? AS DECIMAL(18,2)) refund,
                COALESCE((SELECT SUM(r.amount) FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id),0)-CAST(? AS DECIMAL(18,2)) prior
            FROM pos_orders o WHERE o.business_id=? AND o.id=?) p
        JOIN (SELECT SUM(CAST(COALESCE(t.metadata->>'$.applied',t.metadata->>'$.amount') AS DECIMAL(18,2))) added
            FROM pos_orders o JOIN crm_customer_timeline t ON t.business_id=o.business_id AND t.customer_id=? AND t.type='purchase'
                AND t.created_at>=COALESCE(o.created_at,t.created_at) AND t.metadata->'$.order_id'=o.id
            WHERE o.business_id=? AND o.id=?) a")
        .bind(amount).bind(amount).bind(b).bind(order).bind(customer).bind(b).bind(order)
        .fetch_one(&mut *tx).await?;
    if let Some(off) = off {
        sqlx::query("UPDATE crm_customers SET total_spent=GREATEST(COALESCE(total_spent,0)-CAST(? AS DECIMAL(18,2)),0) WHERE business_id=? AND id=?")
            .bind(off).bind(b).bind(customer).execute(&mut *tx).await?;
    }
    Ok(())
}
