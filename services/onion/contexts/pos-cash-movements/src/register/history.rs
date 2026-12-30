use super::{CashMovement, CurrencyAmount};
use chrono::DateTime;
use onion_platform::pos_history::CLOCK_TOLERANCE_SECONDS;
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
        "payment_method":e.payment_method,"category_id":e.category_id,"supplier_id":e.supplier_id,"supplier_name":e.supplier_name,"bill_id":e.bill_id,"from":e.from_place,"from_id":e.from_place_id,"to":e.to_place,"to_id":e.to_place_id,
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
    flagged(pool, e).await?;
    late(pool, e).await;
    Ok(())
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
    flagged(pool, incoming).await?;
    late(pool, out).await;
    Ok(())
}
/// The till made the entry well before the server received it. The entry has its
/// own line already, so a failure here only leaves this remark out.
async fn late(pool: &MySqlPool, e: &CashMovement) {
    let seconds = |at: &str| DateTime::parse_from_rfc3339(at).map(|at| at.timestamp());
    let (Some(made), Ok(received)) = (&e.occurred_at, seconds(&e.created_at)) else {
        return;
    };
    if !seconds(made).is_ok_and(|made| received - made > CLOCK_TOLERANCE_SECONDS) {
        return;
    }
    let state = json!({"type":e.r#type,"made_at":made});
    if let Err(error) = write(pool, e, "device.synced_late", "", "", state).await {
        eprintln!(
            "POS History device.synced_late for entry {} of business {} not recorded: {error}",
            e.id, e.business_id
        )
    }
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
/// Writes that a manager adjusted the drawer, inside the adjustment's own
/// transaction. The line is about the manager and keeps their name, so it still
/// says who approved it after they leave.
pub async fn adjusted(conn: &mut sqlx::MySqlConnection, e: &CashMovement) -> sqlx::Result<()> {
    let name: Option<String> =
        sqlx::query_scalar("SELECT name FROM pos_users WHERE business_id=? AND id=?")
            .bind(e.business_id)
            .bind(e.pos_user_id)
            .fetch_optional(&mut *conn)
            .await?;
    let mut state = snapshot(e)?;
    if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
        state["approved_by"] = json!(name);
    }
    write(
        &mut *conn,
        e,
        "register.entry.recorded",
        &reason(e),
        "",
        state,
    )
    .await?;
    flagged(conn, e).await
}
/// Who decided on an entry, and how.
pub struct Reviewed<'a> {
    pub status: &'a str,
    pub version: i32,
    pub reason: &'a str,
    pub manager: i64,
    pub roster: Option<i64>,
    pub name: &'a str,
    /// The account the till is signed in with.
    pub device: i64,
}
/// Writes a manager's decision on the entry, inside the decision's own
/// transaction. The states differ in the decision alone: anything else would
/// read as an edit of the entry.
pub async fn reviewed(
    conn: &mut sqlx::MySqlConnection,
    entries: &[CashMovement],
    decision: &Reviewed<'_>,
) -> sqlx::Result<()> {
    let (e, mut before, recorded) = match entries {
        [out, incoming] => (out, swap_state(out, incoming)?, "register.currency.swapped"),
        [e] => (e, snapshot(e)?, "register.entry.recorded"),
        _ => return Err(sqlx::Error::Protocol("no register entry to review".into())),
    };
    before["review_status"] = json!(e.review_status);
    // The line says when an entry was recorded without a PIN, in both states:
    // the decision did not change that.
    if e.pos_user_id.is_none() {
        before["without_pin"] = json!(true);
    }
    let mut after = before.clone();
    after["review_status"] = json!(decision.status);
    if !decision.name.is_empty() {
        after["reviewed_by"] = json!(decision.name);
    }
    let corrected = match decision.version - 1 {
        0 => format!("{recorded}:{}", e.id),
        previous => format!("register.entry.reviewed:{}:v{previous}", e.id),
    };
    let corrects: Option<i64> =
        sqlx::query_scalar("SELECT id FROM pos_audit_log WHERE business_id=? AND history_key=?")
            .bind(e.business_id)
            .bind(corrected)
            .fetch_optional(&mut *conn)
            .await?;
    sqlx::query("INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,recorded_by_user_id,action,entity_type,entity_id,details,reason,before_state,after_state,history_key,corrects_id)
        VALUES(?,?,?,?,?,?,?,'register.entry.reviewed','register_entry',?,'{}',?,?,?,?,?)")
        .bind(e.business_id).bind(e.branch_id).bind(e.terminal_id).bind(e.session_id).bind(decision.manager).bind(decision.roster).bind(decision.device)
        .bind(e.id).bind(decision.reason).bind(before.to_string()).bind(after.to_string()).bind(format!("register.entry.reviewed:{}:v{}", e.id, decision.version)).bind(corrects).execute(conn).await?;
    Ok(())
}
/// Writes that a rejection took more out of the safe than it held. The money is
/// counted by hand, so this stops nothing: a manager should look.
pub async fn safe_flagged(
    conn: &mut sqlx::MySqlConnection,
    entry: &CashMovement,
    decision: &Reviewed<'_>,
    currency: &str,
    left: CurrencyAmount,
) -> sqlx::Result<()> {
    let by = CashMovement {
        employee_id: decision.manager,
        pos_user_id: decision.roster,
        recorded_by_user_id: Some(decision.device),
        ..entry.clone()
    };
    let units = onion_pos_sessions::domain::minor_units(currency);
    write(
        conn,
        &by,
        "register.entry.safe_flagged",
        "safe_below_zero",
        "",
        json!({"flags":["safe_below_zero"],"currency":currency,"amount":left.format(units)}),
    )
    .await
}
async fn flagged<'c>(
    conn: impl sqlx::Executor<'c, Database = sqlx::MySql>,
    e: &CashMovement,
) -> sqlx::Result<()> {
    if let Some(flag) = &e.rate_flag {
        let gap = e
            .exchange_rate
            .as_deref()
            .zip(e.server_exchange_rate.as_deref())
            .and_then(|(a, b)| onion_pos_orders::domain::cash::gap_percent(a, b));
        let state = compact(
            json!({"currency":e.currency,"flag":flag,"exchange_rate":e.exchange_rate,"server_exchange_rate":e.server_exchange_rate,"gap_percent":gap}),
        );
        write(conn, e, "register.entry.rate_flagged", flag, "", state).await?;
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

/// Writes why a manager should look at the bill an entry opened, inside the
/// entry's own transaction.
pub async fn bill_flagged(
    conn: &mut sqlx::MySqlConnection,
    e: &CashMovement,
    flags: &[&str],
) -> sqlx::Result<()> {
    write(
        conn,
        e,
        "register.entry.bill_flagged",
        &flags.join(","),
        "",
        compact(json!({"bill_id": e.bill_id, "supplier_id": e.supplier_id, "flags": flags})),
    )
    .await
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

#[cfg(test)]
mod late_tests {
    use super::*;

    fn entry(id: i64, business: i64, made: Option<&str>) -> CashMovement {
        CashMovement {
            id,
            business_id: business,
            branch_id: 2,
            session_id: 5,
            terminal_id: Some(40),
            employee_id: 20,
            pos_user_id: Some(31),
            recorded_by_user_id: Some(7),
            r#type: "expense".into(),
            amount: 4.0,
            minor_units: 2,
            currency: "USD".into(),
            occurred_at: made.map(Into::into),
            created_at: "2026-12-24T10:00:00Z".into(),
            ..Default::default()
        }
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn an_entry_made_well_before_it_arrived_says_so_once() -> sqlx::Result<()> {
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMPORARY TABLE fixture LIKE pos_audit_log;
             ALTER TABLE fixture RENAME TO pos_audit_log;",
        )
        .execute(&pool)
        .await?;
        let made = "2026-12-24T09:49:59Z";
        for (id, business, made) in [
            (1, 1, Some(made)),
            (2, 1, Some("2026-12-24T09:50:00Z")),
            (3, 1, None),
            (4, 1, Some("2026-12-24T10:05:00Z")),
            (1, 9, Some(made)),
        ] {
            // The till sends an entry again until it hears back.
            for _ in 0..2 {
                record(&pool, &entry(id, business, made)).await?;
            }
        }
        swapped(&pool, &entry(6, 1, Some(made)), &entry(7, 1, Some(made))).await?;
        let late = |id: i64, business: i64| {
            (
                business,
                id,
                20_i64,
                Some(40_i64),
                format!(r#"{{"type": "expense", "made_at": "{made}"}}"#),
            )
        };
        let lines = sqlx::query_as::<_, (i64, i64, i64, Option<i64>, String)>(
            "SELECT business_id,entity_id,employee_id,terminal_id,CAST(after_state AS CHAR)
             FROM pos_audit_log WHERE action='device.synced_late' ORDER BY id",
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(lines, [late(1, 1), late(1, 9), late(6, 1)]);
        Ok(())
    }
}
