//! How much cash an order took, and how much of it and of the order went back already.
use onion_platform::money::from_string;
use sqlx::{MySqlExecutor, Row};

pub(super) struct OrderCash {
    pub paid: i64,
    pub refunded: i64,
    /// Every refund of the order, whichever way the money went back.
    pub returned: i64,
}

/// In cents, or `None` for an order that is not paid. A sale or refund that
/// does not say how much of it was cash is all cash on a cash order and none
/// on any other, as the close counts it.
pub(super) async fn order_cash(
    db: impl MySqlExecutor<'_>,
    business: i64,
    order: i64,
) -> sqlx::Result<Option<OrderCash>> {
    let row = sqlx::query(
        "SELECT CAST(COALESCE(o.cash_amount,IF(o.payment_method='cash',o.total,0),0) AS CHAR) paid,
            CAST((SELECT COALESCE(SUM(COALESCE(r.cash_amount,IF(o.payment_method='cash',r.amount,0))),0)
                FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id) AS CHAR) refunded,
            CAST((SELECT COALESCE(SUM(r.amount),0)
                FROM pos_refunds r WHERE r.business_id=o.business_id AND r.order_id=o.id) AS CHAR) returned
         FROM pos_orders o WHERE o.business_id=? AND o.id=? AND o.payment_status IN ('paid','refunded')",
    )
    .bind(business)
    .bind(order)
    .fetch_optional(db)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let cents = |column: &str| {
        from_string(&row.try_get::<String, _>(column)?).ok_or_else(|| {
            sqlx::Error::Decode(format!("order {order} has no {column} amount").into())
        })
    };
    Ok(Some(OrderCash {
        paid: cents("paid")?,
        refunded: cents("refunded")?,
        returned: cents("returned")?,
    }))
}
