use crate::domain::paddle::PaddleOrder;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

pub(super) async fn paddle_order(
    pool: &MySqlPool,
    business_id: i64,
    order_id: i64,
) -> Result<Option<PaddleOrder>, String> {
    let row = sqlx::query(
        "SELECT CAST(COALESCE(payment_status, '') AS CHAR) AS payment_status, \
                CAST(total AS CHAR) AS total, order_number \
         FROM pos_orders WHERE business_id = ? AND id = ? LIMIT 1",
    )
    .bind(business_id)
    .bind(order_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(None);
    };
    let payment_status = row
        .try_get::<Option<String>, _>("payment_status")
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let total_raw = row
        .try_get::<Option<String>, _>("total")
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    let order_number = row
        .try_get::<Option<String>, _>("order_number")
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    Ok(Some(PaddleOrder {
        payment_status,
        total: total_raw.parse::<f64>().unwrap_or_default(),
        order_number,
    }))
}

pub(super) async fn set_paddle_transaction_id(
    pool: &MySqlPool,
    business_id: i64,
    order_id: i64,
    tx_id: &str,
) -> Result<(), String> {
    sqlx::query("UPDATE pos_orders SET paddle_transaction_id = ? WHERE id = ? AND business_id = ?")
        .bind(if tx_id.is_empty() { None } else { Some(tx_id) })
        .bind(order_id)
        .bind(business_id)
        .execute(pool)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn is_paddle_event_processed(
    pool: &MySqlPool,
    tx_id: &str,
) -> Result<bool, String> {
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM pos_paddle_events_processed WHERE transaction_id = ?",
    )
    .bind(tx_id)
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(count > 0)
}

pub(super) async fn record_paddle_event_processed(
    pool: &MySqlPool,
    tx_id: &str,
    event_type: &str,
    owner_id: i64,
) -> Result<(), String> {
    sqlx::query(
        "INSERT INTO pos_paddle_events_processed (transaction_id, event_type, owner_id) \
         VALUES (?, ?, ?)",
    )
    .bind(tx_id)
    .bind(event_type)
    .bind(owner_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) async fn get_order_id_by_paddle_tx(
    pool: &MySqlPool,
    tx_id: &str,
) -> Result<Option<(i64, i64)>, String> {
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) AS id, CAST(owner_id AS SIGNED) AS owner_id \
         FROM pos_orders WHERE paddle_transaction_id = ? LIMIT 1",
    )
    .bind(tx_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Ok(None);
    };
    let id = row
        .try_get::<i64, _>("id")
        .map_err(|error| error.to_string())?;
    let owner_id = row
        .try_get::<Option<i64>, _>("owner_id")
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    Ok(Some((id, owner_id)))
}

pub(super) async fn mark_order_paid_by_paddle_tx(
    pool: &MySqlPool,
    tx_id: &str,
) -> Result<i64, String> {
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let row = sqlx::query(
        "SELECT CAST(id AS SIGNED) AS id, CAST(business_id AS SIGNED) AS business_id, \
                CAST(COALESCE(payment_status, '') AS CHAR) AS payment_status \
         FROM pos_orders WHERE paddle_transaction_id = ? LIMIT 1 FOR UPDATE",
    )
    .bind(tx_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    let Some(row) = row else {
        return Err("sql: no rows in result set".to_string());
    };
    let order_id = row
        .try_get::<i64, _>("id")
        .map_err(|error| error.to_string())?;
    let business_id = row
        .try_get::<i64, _>("business_id")
        .map_err(|error| error.to_string())?;
    let payment_status = row
        .try_get::<Option<String>, _>("payment_status")
        .map_err(|error| error.to_string())?
        .unwrap_or_default();
    if payment_status == "paid" {
        tx.commit().await.map_err(|error| error.to_string())?;
        return Ok(0);
    }
    let result = sqlx::query(
        "UPDATE pos_orders SET status = 'paid', payment_status = 'paid', paid_at = NOW() \
         WHERE id = ? AND business_id = ? AND paddle_transaction_id = ? \
           AND payment_status <> 'paid'",
    )
    .bind(order_id)
    .bind(business_id)
    .bind(tx_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    let affected = result.rows_affected() as i64;
    if affected == 1 {
        crate::infrastructure::settlement::inventory(
            &mut tx,
            business_id,
            order_id,
            "pos_order_paid",
        )
        .await
        .map_err(|_| "failed to record POS paid order fact".to_string())?;
    }
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(affected)
}
