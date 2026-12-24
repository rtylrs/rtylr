//! Keeps a customer's spend and visits in step with their till sales.
use sqlx::MySqlConnection;

#[cfg(test)]
mod tests;

/// Counts a paid sale for its customer, net of refunds already given. Foreign currency sales count
/// as a visit only. A guest's own menu order was counted, or declined, at checkout.
pub(super) async fn add(tx: &mut MySqlConnection, b: i64, order: i64) -> sqlx::Result<()> {
    let sale = sqlx::query_as::<_, (i64, i64, String, String)>(
        "SELECT c.id,c.owner_id,o.order_number,CAST(IF(COALESCE(NULLIF(UPPER(TRIM(l.currency)),''),b.currency)<=>b.currency,
            GREATEST(o.total-COALESCE((SELECT SUM(r.amount) FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id),0),0),0) AS CHAR)
        FROM pos_orders o JOIN businesses b ON b.id=o.business_id
        JOIN crm_customers c ON c.business_id=o.business_id AND c.id=o.customer_id
        LEFT JOIN pos_locations l ON l.business_id=o.business_id AND l.id=o.location_id
        WHERE o.business_id=? AND o.id=? AND COALESCE(o.customer_phone,'')<>COALESCE(NULLIF(c.phone,''),'-')",
    )
    .bind(b)
    .bind(order)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((customer, owner, number, amount)) = sale else {
        return Ok(());
    };
    // Capped, so a customer at the column's limit never blocks the order's stock.
    sqlx::query("UPDATE crm_customers SET total_spent=LEAST(COALESCE(total_spent,0)+?,99999999.99),visit_count=COALESCE(visit_count,0)+1,last_visit_at=NOW()
        WHERE business_id=? AND id=?").bind(&amount).bind(b).bind(customer).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO crm_customer_timeline(owner_id,business_id,customer_id,type,description,metadata)
        VALUES(?,?,?,'purchase',?,JSON_OBJECT('order_id',?,'amount',CAST(? AS DECIMAL(18,2))))")
        .bind(owner).bind(b).bind(customer).bind(&number).bind(order).bind(&amount).execute(&mut *tx).await?;
    Ok(())
}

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
