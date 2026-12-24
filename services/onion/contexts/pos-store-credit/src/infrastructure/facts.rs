//! Each store credit row tells Finance about itself once, in the transaction
//! that writes it, so the journal can post it exactly once. Rows are only
//! announced while the business posts its Register to Finance.

use sqlx::MySqlConnection;

/// Records the fact for one store credit row. Every writer of
/// `pos_store_credit_transactions` calls this in the same transaction. A
/// redeem spent on an order carries its `order_id`; one without an order is
/// spent on invoices, whose Finance payments post it instead.
pub async fn record_fact(
    conn: &mut MySqlConnection,
    b: i64,
    transaction: i64,
) -> sqlx::Result<bool> {
    if !onion_platform::feature_flags::register_enabled(&mut *conn, b, 0).await? {
        return Ok(false);
    }
    // A plain read, so the location and Register entry rows stay unlocked.
    let payload: String = sqlx::query_scalar("SELECT CAST(JSON_OBJECT('type',t.type,'customer_id',t.customer_id,
            'location_id',COALESCE(t.location_id,0),'location_name',COALESCE(l.name,''),
            'amount',CAST(ABS(t.amount) AS CHAR),'currency',t.currency,'method',COALESCE(m.payment_method,''),
            'order_id',COALESCE(t.order_id,0),'reverses_id',COALESCE(t.reverses_id,0),
            'occurred_on',DATE_FORMAT(COALESCE(m.occurred_at,m.created_at,t.created_at,UTC_TIMESTAMP()),'%Y-%m-%d'),
            'note',COALESCE(t.note,'')) AS CHAR)
        FROM pos_store_credit_transactions t
        LEFT JOIN pos_locations l ON l.business_id=t.business_id AND l.id=t.location_id
        LEFT JOIN pos_cash_movements m ON m.business_id=t.business_id AND m.id=t.register_entry_id
        WHERE t.business_id=? AND t.id=?")
        .bind(b)
        .bind(transaction)
        .fetch_one(&mut *conn)
        .await?;
    let written = sqlx::query("INSERT INTO pos_outbox(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES(?,'pos_store_credit_recorded','pos_store_credit',?,?,?,UTC_TIMESTAMP())
        ON DUPLICATE KEY UPDATE id=id")
        .bind(b)
        .bind(transaction)
        .bind(payload)
        .bind(format!("pos_store_credit_recorded:pos_store_credit:{transaction}"))
        .execute(&mut *conn)
        .await?;
    Ok(written.rows_affected() == 1)
}
