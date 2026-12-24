use onion_platform::backplane::Backplane;
use sqlx::MySqlPool;

const PAID: &str = "pos_order_paid";
const RETURN: &str = "pos_order_refunded";
const ACCOUNT: &str = "pos_order_charged_to_account";
#[cfg(test)]
mod tests;

async fn apply(pool: &MySqlPool, b: i64, order: i64, kind: &str) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    // Serialize immediate delivery and retries before inspecting the ledger or invoice source.
    sqlx::query("SELECT id FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE")
        .bind(b)
        .bind(order)
        .fetch_one(&mut *tx)
        .await?;
    let pending=sqlx::query_as::<_,(u64,String)>("SELECT id,CAST(payload AS CHAR) FROM pos_outbox WHERE business_id=?
        AND subject_type='pos_order' AND subject_id=? AND event_type=? AND dedupe_key=? AND relayed_at IS NULL FOR UPDATE")
        .bind(b).bind(order).bind(kind).bind(format!("{kind}:pos_order:{order}")).fetch_optional(&mut *tx).await?;
    let Some((id, raw)) = pending else {
        return tx.commit().await;
    };
    match kind {
        PAID | RETURN => {
            let sale = serde_json::from_str(&raw).map_err(|e| sqlx::Error::Decode(e.into()))?;
            onion_erp_stock_transfers::infrastructure::pos::apply(
                &mut tx,
                b,
                order,
                sale,
                kind == RETURN,
            )
            .await?;
            if kind == PAID {
                super::spend::add(&mut tx, b, order).await?;
            }
        }
        ACCOUNT => {
            let charge = serde_json::from_str(&raw).map_err(|e| sqlx::Error::Decode(e.into()))?;
            onion_finance_quotes::infrastructure::pos::invoice(&mut tx, b, order, charge).await?;
        }
        _ => {
            return Err(sqlx::Error::Protocol(
                "unsupported POS settlement event".into(),
            ))
        }
    }
    // Leave platform dispatch pending for other subscribers.
    sqlx::query("INSERT INTO platform_events(business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        SELECT business_id,event_type,subject_type,subject_id,payload,CONCAT('pos:',dedupe_key),CAST(occurred_at AS DATETIME) AS occurred_at FROM pos_outbox WHERE business_id=? AND id=?
        ON DUPLICATE KEY UPDATE id=platform_events.id")
        .bind(b).bind(id).execute(&mut *tx).await?;
    sqlx::query("UPDATE pos_outbox SET relayed_at=CURRENT_TIMESTAMP WHERE business_id=? AND id=? AND relayed_at IS NULL")
        .bind(b).bind(id).execute(&mut *tx).await?;
    tx.commit().await
}

pub(super) async fn deliver(pool: &MySqlPool, b: i64, order: i64) -> sqlx::Result<()> {
    if b <= 0 || order <= 0 {
        return Err(sqlx::Error::Protocol("invalid POS settlement scope".into()));
    }
    // Most orders have one fact to deliver, so only open a transaction for those that are waiting.
    // Each is checked again under the order's lock.
    let key = |kind| format!("{kind}:pos_order:{order}");
    let pending = sqlx::query_scalar::<_, String>(
        "SELECT event_type FROM pos_outbox WHERE business_id=? AND dedupe_key IN (?,?,?)
         AND subject_type='pos_order' AND subject_id=? AND relayed_at IS NULL",
    )
    .bind(b)
    .bind(key(PAID))
    .bind(key(RETURN))
    .bind(key(ACCOUNT))
    .bind(order)
    .fetch_all(pool)
    .await?;
    let waiting = |kind| pending.iter().any(|pending| pending == kind);
    let mut stock = Ok(());
    for kind in [PAID, RETURN] {
        if stock.is_ok() && waiting(kind) {
            stock = apply(pool, b, order, kind).await;
        }
    }
    let finance = if waiting(ACCOUNT) {
        apply(pool, b, order, ACCOUNT).await
    } else {
        Ok(())
    };
    stock.and(finance)
}

pub async fn retry(pool: &MySqlPool) -> Result<(), String> {
    let backplane = Backplane::from_env()?;
    let mut cursor = 0_u64;
    let mut failed = 0;
    loop {
        let batch=sqlx::query_as::<_,(u64,i64,i64)>("SELECT id,business_id,subject_id FROM pos_outbox
            WHERE relayed_at IS NULL AND id>? AND subject_type='pos_order' AND event_type IN (?,?,?) ORDER BY id LIMIT 100")
            .bind(cursor).bind(PAID).bind(RETURN).bind(ACCOUNT).fetch_all(pool).await.map_err(|e|e.to_string())?;
        if batch.is_empty() {
            break;
        }
        let mut seen = std::collections::HashSet::new();
        for (id, b, order) in batch {
            cursor = id;
            if !seen.insert((b, order)) {
                continue;
            }
            if deliver(pool, b, order).await.is_err() {
                failed += 1
            }
            backplane
                .invalidate(&crate::application::delivery_keys(b))
                .await;
        }
    }
    if failed > 0 {
        return Err(format!("{failed} POS orders still pending delivery"));
    }
    Ok(())
}
