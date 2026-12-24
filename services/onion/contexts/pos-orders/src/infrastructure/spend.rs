//! Takes till refunds off a customer's spend. Paid sales are added by the worker.
use sqlx::MySqlConnection;

/// Takes a refund off the customer's spend when the sale was counted there.
pub(super) async fn take_back(
    tx: &mut MySqlConnection,
    b: i64,
    order: i64,
    amount: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE crm_customers c JOIN pos_orders o ON o.business_id=c.business_id AND o.customer_id=c.id
        SET c.total_spent=GREATEST(COALESCE(c.total_spent,0)-?,0) WHERE o.business_id=? AND o.id=? AND EXISTS(
            SELECT 1 FROM crm_customer_timeline t WHERE t.business_id=c.business_id AND t.customer_id=c.id
            AND t.type='purchase' AND t.metadata->'$.order_id'=o.id AND t.metadata->'$.amount'>0)")
        .bind(amount).bind(b).bind(order).execute(&mut *tx).await?;
    Ok(())
}
