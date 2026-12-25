use super::{CashMovement, CurrencyAmount};
use serde_json::{json, Value};
use sqlx::MySqlPool;

pub fn compact(mut state: Value) -> Value {
    if let Some(fields) = state.as_object_mut() {
        fields.retain(|_, v| !v.is_null())
    }
    state
}
pub fn formatted(amount: f64, units: i32) -> sqlx::Result<String> {
    CurrencyAmount::from_float64(amount)
        .map(|a| a.format(units))
        .map_err(|_| sqlx::Error::Protocol("invalid register amount".into()))
}
fn snapshot(e: &CashMovement) -> sqlx::Result<Value> {
    Ok(compact(
        json!({"type":e.r#type,"customer_id":e.customer_id,"amount":formatted(e.amount,e.minor_units)?,"currency":e.currency,
        "exchange_rate":e.exchange_rate,"server_exchange_rate":e.server_exchange_rate,"rate_flag":e.rate_flag,
        "base_amount":e.base_amount.map(|a|formatted(a,e.base_minor_units)).transpose()?,"base_currency":e.base_currency,
        "payment_method":e.payment_method,"category_id":e.category_id,"supplier_id":e.supplier_id,"supplier_name":e.supplier_name,"from":e.from_place,"from_id":e.from_place_id,"to":e.to_place,"to_id":e.to_place_id,
        "reference_number":e.reference_number,"receipt_name":e.receipt_name,"attachment_url":e.attachment_url,"description":e.description,
        "reason":e.reason,"review_status":e.review_status,"client_entry_id":e.client_entry_id,"swap_key":e.swap_key,"occurred_at":e.occurred_at}),
    ))
}
pub async fn receipt(pool: &MySqlPool, e: &CashMovement) -> sqlx::Result<()> {
    write(
        pool,
        e,
        "register.entry.receipt_attached",
        "",
        "",
        snapshot(e)?,
    )
    .await
}
fn reason(e: &CashMovement) -> String {
    let mut reason = e.reason.clone().unwrap_or_default();
    if reason.chars().count() > 255 {
        reason = reason.chars().take(254).chain(['…']).collect()
    }
    reason
}
pub async fn record(pool: &MySqlPool, e: &CashMovement) -> sqlx::Result<()> {
    recorded(pool, e).await?;
    flagged(pool, e).await
}
async fn recorded(pool: &MySqlPool, e: &CashMovement) -> sqlx::Result<()> {
    let reason = reason(e);
    let state = snapshot(e)?;
    write(
        pool,
        e,
        "register.entry.recorded",
        &reason,
        e.note.as_deref().unwrap_or_default(),
        state,
    )
    .await
}
fn swap_state(out: &CashMovement, incoming: &CashMovement) -> sqlx::Result<Value> {
    let leg = |entry: &CashMovement| -> sqlx::Result<Value> {
        Ok(compact(
            json!({"amount":formatted(entry.amount,entry.minor_units)?,"currency":entry.currency,"exchange_rate":entry.exchange_rate,"rate_flag":entry.rate_flag,"entry_id":entry.id}),
        ))
    };
    Ok(json!({"swap_key":out.swap_key,"out":leg(out)?,"in":leg(incoming)?}))
}
pub async fn swapped(
    pool: &MySqlPool,
    out: &CashMovement,
    incoming: &CashMovement,
) -> sqlx::Result<()> {
    recorded(pool, out).await?;
    recorded(pool, incoming).await?;
    write(
        pool,
        out,
        "register.currency.swapped",
        &reason(out),
        "",
        swap_state(out, incoming)?,
    )
    .await?;
    flagged(pool, out).await?;
    flagged(pool, incoming).await
}
/// Writes that an entry was undone, on the entry itself, inside the undo's
/// own transaction. A swap gets one line, on the line that recorded the swap.
pub async fn voided(
    conn: &mut sqlx::MySqlConnection,
    entries: &[CashMovement],
    device: i64,
    reason: &str,
    note: Option<&str>,
) -> sqlx::Result<()> {
    let (e, state, recorded) = match entries {
        [out, incoming] => (out, swap_state(out, incoming)?, "register.currency.swapped"),
        [e] => (e, snapshot(e)?, "register.entry.recorded"),
        _ => return Err(sqlx::Error::Protocol("no register entry to undo".into())),
    };
    let mut after = state.clone();
    after["review_status"] = json!("voided");
    let corrects: Option<i64> =
        sqlx::query_scalar("SELECT id FROM pos_audit_log WHERE business_id=? AND history_key=?")
            .bind(e.business_id)
            .bind(format!("{recorded}:{}", e.id))
            .fetch_optional(&mut *conn)
            .await?;
    sqlx::query("INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id,details,reason,note,before_state,after_state,history_key,corrects_id)
        VALUES(?,?,?,?,?,?,?,'register.entry.voided','register_entry',?,'{}',?,?,?,?,?,?)")
        .bind(e.business_id).bind(e.branch_id).bind(e.terminal_id).bind(e.session_id).bind(e.employee_id).bind(e.pos_user_id).bind(device)
        .bind(e.id).bind(reason).bind(note.unwrap_or_default()).bind(state.to_string()).bind(after.to_string()).bind(format!("register.entry.voided:{}", e.id)).bind(corrects).execute(conn).await?;
    Ok(())
}
async fn flagged(pool: &MySqlPool, e: &CashMovement) -> sqlx::Result<()> {
    if let Some(flag) = &e.rate_flag {
        let gap = e
            .exchange_rate
            .as_deref()
            .zip(e.server_exchange_rate.as_deref())
            .and_then(|(a, b)| onion_pos_orders::domain::cash::gap_percent(a, b));
        let state = compact(
            json!({"currency":e.currency,"flag":flag,"exchange_rate":e.exchange_rate,"server_exchange_rate":e.server_exchange_rate,"gap_percent":gap}),
        );
        write(pool, e, "register.entry.rate_flagged", flag, "", state).await?;
    }
    Ok(())
}
/// Writes what arrived with an entry, and why a manager should look at it, inside the entry's
/// own transaction: a retried entry is a duplicate before it gets here.
pub async fn goods(
    conn: &mut sqlx::MySqlConnection,
    e: &CashMovement,
    flags: &[&str],
    state: Value,
) -> sqlx::Result<()> {
    write(
        &mut *conn,
        e,
        "register.entry.goods_received",
        "",
        "",
        state.clone(),
    )
    .await?;
    if !flags.is_empty() {
        let mut flagged = state;
        flagged["flags"] = json!(flags);
        write(
            conn,
            e,
            "register.entry.goods_flagged",
            &flags.join(","),
            "",
            flagged,
        )
        .await?;
    }
    Ok(())
}
async fn write<'c>(
    conn: impl sqlx::Executor<'c, Database = sqlx::MySql>,
    e: &CashMovement,
    action: &str,
    reason: &str,
    note: &str,
    state: Value,
) -> sqlx::Result<()> {
    let before = (action == "register.entry.receipt_attached").then(|| {
        let mut old = state.clone();
        old["attachment_url"] = Value::Null;
        compact(old).to_string()
    });
    sqlx::query("INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id,details,reason,note,before_state,after_state,history_key)
        VALUES(?,?,?,?,?,?,?,?,'register_entry',?,'{}',?,?,?,?,?) ON DUPLICATE KEY UPDATE id=id")
        .bind(e.business_id).bind(e.branch_id).bind(e.terminal_id).bind(e.session_id).bind(e.employee_id).bind(e.pos_user_id).bind(e.recorded_by_user_id)
        .bind(action).bind(e.id).bind(reason).bind(note).bind(before).bind(state.to_string()).bind(format!("{action}:{}",e.id)).execute(conn).await?;
    Ok(())
}
