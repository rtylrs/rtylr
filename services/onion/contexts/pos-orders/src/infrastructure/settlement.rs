use super::{history, refund_cash::order_cash, resume, SqlOrders};
use crate::{
    application::resume::{person_may, Change, REFUND, VOID},
    domain::{
        resume::Failure,
        settlement::{refundable, voidable, Refund, Reversal},
    },
};
use onion_platform::money::{format_cents, from_string};
use serde_json::{json, Value};
use sqlx::{MySqlConnection, Row};

pub(super) enum Drawer {
    Open,
    Closed,
}

// Lock the chosen drawer after the order until commit, even if a refund
// selected its target from an earlier consistent read.
pub(super) async fn lock_cash_session(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
    sale_location: Option<i64>,
) -> Result<Drawer, Failure> {
    let (location, status, closed) = sqlx::query_as::<_, (i64, Option<String>, bool)>(
        "SELECT COALESCE(location_id,0),status,closed_at IS NOT NULL
         FROM pos_sessions WHERE business_id=? AND id=? FOR SHARE",
    )
    .bind(business)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(|error| {
        eprintln!("failed to lock POS settlement session: {error}");
        Failure::Internal
    })?
    .ok_or(Failure::ClosedSession)?;
    if sale_location.is_some_and(|expected| expected != location || expected < 0) {
        return Err(Failure::ClosedSession);
    }
    match (status.as_deref(), closed) {
        (Some("open"), false) => Ok(Drawer::Open),
        (Some("closed"), true) => Ok(Drawer::Closed),
        _ => Err(Failure::ClosedSession),
    }
}

pub(super) async fn fact(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
    kind: &str,
    payload: Value,
) -> Result<(), Failure> {
    sqlx::query("INSERT INTO pos_outbox (business_id,event_type,subject_type,subject_id,payload,dedupe_key,occurred_at)
        VALUES (?,?,'pos_order',?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
        .bind(business).bind(kind).bind(id).bind(payload.to_string()).bind(format!("{kind}:pos_order:{id}"))
        .bind(chrono::Utc::now().naive_utc()).execute(conn).await?;
    Ok(())
}
pub(super) async fn inventory(
    conn: &mut MySqlConnection,
    business: i64,
    id: i64,
    kind: &str,
) -> Result<(), Failure> {
    let branch:i64=sqlx::query_scalar("SELECT CAST(COALESCE(NULLIF(o.location_id,0),NULLIF(o.branch_id,0),NULLIF(s.location_id,0),0) AS SIGNED)
        FROM pos_orders o LEFT JOIN pos_sessions s ON s.id=o.session_id AND s.business_id=o.business_id WHERE o.business_id=? AND o.id=?")
        .bind(business).bind(id).fetch_one(&mut *conn).await?;
    let rows=sqlx::query_as::<_,(i64,String)>("SELECT i.menu_item_id,CAST(i.quantity AS CHAR) FROM pos_order_items i
        JOIN pos_orders o ON o.id=i.order_id WHERE o.business_id=? AND o.id=? AND i.menu_item_id IS NOT NULL
        AND COALESCE(i.status,'pending')!='cancelled' ORDER BY i.id").bind(business).bind(id).fetch_all(&mut *conn).await?;
    let mut items = Vec::with_capacity(rows.len());
    for (product, q) in rows {
        let quantity = q.parse::<f64>().map_err(|_| Failure::Internal)?;
        items.push(json!({"product_id":product,"quantity":quantity}));
    }
    fact(
        conn,
        business,
        id,
        kind,
        json!({"branch_id":branch,"items":items}),
    )
    .await
}
pub(super) async fn reverse(
    repo: &SqlOrders,
    change: Change<'_, Reversal>,
) -> Result<Option<i64>, Failure> {
    let (business, id, staff) = (change.business, change.id, change.user.user_id);
    let (mut before, branch) = resume::original(repo, business, id).await?;
    // With or without an operator token, the account must hold the action at
    // the order's location; the locked read below confirms the location.
    change.edit.authorize(branch)?;
    let (actor, person) = change
        .identify_at(repo, branch)
        .await
        .map_err(Failure::Actor)?;
    let mut tx = repo.0.begin().await?;
    let row=sqlx::query("SELECT status,payment_status,payment_method,session_id,terminal_id,COALESCE(NULLIF(location_id,0),branch_id,0) branch,
        CAST(total AS CHAR) total,CAST(amount_paid AS CHAR) paid,CAST(change_due AS CHAR) change_due
        FROM pos_orders WHERE business_id=? AND id=? FOR UPDATE")
        .bind(business).bind(id).fetch_optional(&mut *tx).await?.ok_or(Failure::Missing("Order not found"))?;
    if row.try_get::<i64, _>("branch")? != branch {
        return Err(Failure::Actor(crate::domain::resume::Refusal::Location));
    }
    before.status = row.try_get("status")?;
    let payment = row
        .try_get::<Option<String>, _>("payment_status")?
        .unwrap_or_default();
    let terminal = row
        .try_get::<Option<i64>, _>("terminal_id")?
        .filter(|v| *v > 0);
    // With a PIN sign-in, the Team role of the person behind it decides too.
    let pin = change.edit.own() && resume::Pin::of(&change, &actor, branch)?.is_some();
    let paid_out = if let Some(refund) = &change.edit.refund {
        if let Some(key) = refund.key.as_deref() {
            if let Some(refund_id) = replayed(&mut tx, business, id, key, refund).await? {
                return Ok(Some(refund_id));
            }
        }
        if pin && !person_may(&person, REFUND, branch) {
            return Err(Failure::Setting(NO_REFUNDS));
        }
        let method = row
            .try_get::<Option<String>, _>("payment_method")?
            .unwrap_or_default();
        refundable(&before.status, &payment, &method)?;
        // A primary method cannot tell us how to return a gift-funded split.
        if sqlx::query_scalar::<_, i64>(
            "SELECT 1 FROM pos_audit_log WHERE business_id=? AND entity_id=?
                AND entity_type='order' AND action='gift_card.settled' LIMIT 1",
        )
        .bind(business)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| {
            eprintln!("failed to check gift settlement before refund: {error}");
            Failure::Internal
        })?
        .is_some()
        {
            return Err(Failure::GiftRefund);
        }
        let cash = refund.needs_drawer(&method);
        // Cash leaves the caller's own drawer, so prefer their register at the
        // order's location; one elsewhere is refused below, not skipped.
        let session = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM pos_sessions WHERE business_id=? AND staff_id=? AND status='open'
            ORDER BY COALESCE(location_id,0)=? DESC,id DESC LIMIT 1",
        )
        .bind(business)
        .bind(staff)
        .bind(branch)
        .fetch_optional(&mut *tx)
        .await?
        .or(row.try_get("session_id")?)
        .filter(|n| *n > 0);
        let prior:String=sqlx::query_scalar("SELECT CAST(COALESCE(SUM(amount),0) AS CHAR) FROM pos_refunds WHERE business_id=? AND order_id=?")
            .bind(business).bind(id).fetch_one(&mut *tx).await?;
        let cents = |key: &str| -> Result<i64, Failure> {
            match row.try_get::<Option<String>, _>(key)? {
                Some(value) => from_string(&value).ok_or(Failure::Internal),
                None => Ok(0),
            }
        };
        let (amount, full) = refund.check(
            cents("total")?,
            cents("paid")?,
            cents("change_due")?,
            from_string(&prior).ok_or(Failure::Internal)?,
        )?;
        let held = order_cash(&mut *tx, business, id)
            .await?
            .ok_or(Failure::Internal)?;
        refund.check_cash(held.paid, held.refunded)?;
        if cash && session.is_none() {
            return Err(Failure::RefundDrawer);
        }
        if let Some(target) = session {
            // One exclusive statement checks the drawer and counts the refund,
            // so two refunds on one drawer never upgrade a shared lock.
            let counted = if cash {
                sqlx::query("UPDATE pos_sessions SET total_refunds=total_refunds+? WHERE business_id=? AND id=?
                    AND status='open' AND closed_at IS NULL AND COALESCE(location_id,0)=?")
                    .bind(format_cents(amount)).bind(business).bind(target).bind(branch)
            } else {
                sqlx::query("UPDATE pos_sessions SET total_refunds=total_refunds+? WHERE business_id=? AND id=?")
                    .bind(format_cents(amount)).bind(business).bind(target)
            }
            .execute(&mut *tx)
            .await?;
            if cash && counted.rows_affected() == 0 {
                return Err(Failure::RefundDrawer);
            }
        }
        let result=sqlx::query("INSERT INTO pos_refunds (owner_id,business_id,order_id,session_id,amount,cash_amount,reason,refunded_by,idempotency_key)
            VALUES (?,?,?,?,?,?,NULLIF(?,''),?,?)").bind(business).bind(business).bind(id).bind(session)
            .bind(format_cents(amount)).bind(refund.cash_cents().map(format_cents)).bind(&change.edit.reason).bind(staff).bind(refund.key.as_deref())
            .execute(&mut *tx).await.map_err(|error| {
                if error.as_database_error().is_some_and(|e| e.is_unique_violation()) {
                    Failure::Conflict(REUSED_KEY)
                } else {
                    error.into()
                }
            })?;
        let refund_id = i64::try_from(result.last_insert_id()).map_err(|_| Failure::Internal)?;
        super::spend::take_back(&mut tx, business, id, &format_cents(amount)).await?;
        if full {
            sqlx::query("UPDATE pos_orders SET status='refunded',payment_status='refunded' WHERE business_id=? AND id=?")
                .bind(business).bind(id).execute(&mut *tx).await?;
            inventory(&mut tx, business, id, "pos_order_refunded").await?;
        }
        Some(history::PaidOut {
            refund: refund_id,
            session,
        })
    } else {
        if voidable(&before.status, &payment)? {
            if pin && !person_may(&person, VOID, branch) {
                return Err(Failure::Setting(NO_VOIDS));
            }
            sqlx::query("UPDATE pos_orders SET status='voided',notes=CONCAT(COALESCE(notes,''),?) WHERE business_id=? AND id=? AND status<>'voided'")
                .bind(format!(" [Voided: {}]",change.edit.reason)).bind(business).bind(id).execute(&mut *tx).await?;
        }
        None
    };
    tx.commit().await?;
    let refund_id = paid_out.as_ref().map(|paid| paid.refund);
    if branch > 0
        && history::record(
            &repo.0,
            &before,
            business,
            branch,
            terminal,
            actor,
            staff,
            history::Event::Reversal(&change.edit, paid_out),
        )
        .await
        .is_err()
    {
        eprintln!("failed to record POS reversal history")
    }
    Ok(refund_id)
}

const NO_REFUNDS: &str = "Your POS settings do not allow refunds";
const NO_VOIDS: &str = "Your POS settings do not allow voids";
const REUSED_KEY: &str = "This refund key was already used for a different refund";

// Runs under the order lock, so a retry waits for the first attempt to commit.
async fn replayed(
    conn: &mut MySqlConnection,
    business: i64,
    order: i64,
    key: &str,
    refund: &Refund,
) -> Result<Option<i64>, Failure> {
    let Some((id, refunded, amount, cash)) = sqlx::query_as::<_, (i64, i64, String, Option<String>)>(
        "SELECT id,order_id,CAST(amount AS CHAR),CAST(cash_amount AS CHAR) FROM pos_refunds WHERE business_id=? AND idempotency_key=?",
    )
    .bind(business)
    .bind(key)
    .fetch_optional(conn)
    .await?
    else {
        return Ok(None);
    };
    let cash = match cash {
        Some(cash) => Some(from_string(&cash).ok_or(Failure::Internal)?),
        None => None,
    };
    if refunded != order
        || from_string(&amount) != Some(refund.cents())
        || cash != refund.cash_cents()
    {
        return Err(Failure::Conflict(REUSED_KEY));
    }
    Ok(Some(id))
}
