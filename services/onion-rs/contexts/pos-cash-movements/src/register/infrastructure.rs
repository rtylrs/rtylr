use super::{posting, CashMovement, CurrencyAmount, Failure};
use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use onion_pos_sessions::domain::minor_units;
use sqlx::{MySqlConnection, MySqlPool, Row};
impl From<sqlx::Error> for Failure {
    fn from(_err: sqlx::Error) -> Self {
        #[cfg(test)]
        eprintln!("register query: {_err:?}");
        Self::Storage
    }
}
fn timestamp(at: NaiveDateTime) -> String {
    at.and_utc().to_rfc3339_opts(SecondsFormat::Secs, true)
}
pub(super) async fn existing(
    conn: &mut MySqlConnection,
    b: i64,
    location: i64,
    key: &str,
) -> Result<Option<CashMovement>, Failure> {
    let Some(r)=sqlx::query("SELECT m.*,CAST(amount AS CHAR) amt,CAST(exchange_rate AS CHAR) rate,CAST(server_exchange_rate AS CHAR) server_rate,CAST(base_amount AS CHAR) base_amt
        FROM pos_cash_movements m WHERE business_id=? AND client_entry_id=? LIMIT 1")
        .bind(b).bind(key).fetch_optional(conn).await? else{return Ok(None)};
    if r.try_get::<i64, _>("branch_id")? != location {
        return Err(Failure::Missing("Register entry not found"));
    }
    let code: String = r.try_get("currency")?;
    let base: String = r.try_get("base_currency")?;
    let amount = |key: &str| {
        r.try_get::<Option<String>, _>(key)?
            .map(|s| {
                CurrencyAmount::parse(&s)
                    .map(|a| a.float64())
                    .map_err(|_| Failure::Storage)
            })
            .transpose()
    };
    let rate = |key: &str| {
        r.try_get::<Option<String>, _>(key)
            .map(|v| v.map(|s| s.trim_end_matches('0').trim_end_matches('.').to_owned()))
    };
    Ok(Some(CashMovement {
        id: r.try_get("id")?,
        business_id: b,
        branch_id: location,
        terminal_id: r.try_get("terminal_id")?,
        session_id: r.try_get("session_id")?,
        employee_id: r.try_get("employee_id")?,
        pos_user_id: r.try_get("pos_user_id")?,
        recorded_by_user_id: r.try_get("recorded_by_user_id")?,
        client_entry_id: r.try_get("client_entry_id")?,
        swap_key: r.try_get("swap_key")?,
        r#type: r.try_get("type")?,
        customer_id: r.try_get("customer_id")?,
        amount: amount("amt")?.ok_or(Failure::Storage)?,
        minor_units: minor_units(&code),
        currency: code,
        exchange_rate: rate("rate")?,
        server_exchange_rate: rate("server_rate")?,
        rate_flag: r.try_get("rate_flag")?,
        base_amount: amount("base_amt")?,
        base_minor_units: minor_units(&base),
        base_currency: base,
        payment_method: r.try_get("payment_method")?,
        category_id: r.try_get("category_id")?,
        from_place: r.try_get("from_place")?,
        from_place_id: r.try_get("from_place_id")?,
        to_place: r.try_get("to_place")?,
        to_place_id: r.try_get("to_place_id")?,
        reference_number: r.try_get("reference_number")?,
        receipt_name: r.try_get("receipt_name")?,
        attachment_url: r.try_get("attachment_url")?,
        description: r.try_get("description")?,
        reason: r.try_get("reason")?,
        note: r.try_get("note")?,
        review_status: r.try_get("review_status")?,
        approved_by: r.try_get("approved_by")?,
        occurred_at: r
            .try_get::<Option<NaiveDateTime>, _>("occurred_at")?
            .map(timestamp),
        created_at: timestamp(r.try_get("created_at")?),
    }))
}
pub async fn record(
    pool: &MySqlPool,
    mut m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
) -> Result<(CashMovement, bool), Failure> {
    let b = m.business_id;
    let loc = m.branch_id;
    let key = m.client_entry_id.clone().ok_or(Failure::Invalid)?;
    let mut conn = pool.acquire().await?;
    if let Some(found) = existing(&mut conn, b, loc, &key).await? {
        return Ok((found, true));
    }
    if let Some(c) = m.customer_id {
        if sqlx::query("SELECT id FROM crm_customers WHERE business_id=? AND id=?")
            .bind(b)
            .bind(c)
            .fetch_optional(&mut *conn)
            .await?
            .is_none()
        {
            return Err(Failure::Missing("Customer not found"));
        }
    }
    let (base,location,threshold,name,zone)=sqlx::query_as::<_,(String,String,String,String,String)>("SELECT COALESCE(NULLIF(UPPER(TRIM(b.currency)),''),'USD'),UPPER(TRIM(COALESCE(l.currency,''))),
        CAST(COALESCE(s.register_rate_gap_percent,5) AS CHAR),l.name,COALESCE(b.timezone,'UTC') FROM pos_locations l JOIN businesses b ON b.id=l.business_id
        LEFT JOIN business_currency_settings s ON s.business_id=b.id WHERE b.id=? AND l.id=?")
        .bind(b).bind(loc).fetch_optional(&mut *conn).await?.ok_or(Failure::Missing("Location not found"))?;
    let quotes =
        onion_pos_orders::infrastructure::load_quotes(&mut conn, b, base, location, threshold)
            .await?;
    if m.currency.is_empty() {
        m.currency = quotes.location.clone()
    }
    if m.currency.is_empty() {
        m.currency = quotes.base.clone()
    }
    if m.currency != quotes.base
        && m.currency != quotes.location
        && !quotes.accepted.contains_key(&m.currency)
    {
        return Err(Failure::Currency);
    }
    if !amount.fits(minor_units(&m.currency)) {
        return Err(Failure::Precision);
    }
    let decision = quotes
        .entry_rate(&m.currency, amount, m.exchange_rate.as_deref())
        .map_err(|_| Failure::Invalid)?;
    let (rate, server, flag, converted) = match decision {
        Some((r, v)) => (Some(r.value), r.server, r.flag, Some(v.string())),
        None => (None, None, Some("no_server_rate"), None),
    };
    let posts = posting::enabled(&mut conn, b).await?;
    if m.r#type == "expense" {
        if !posts {
            return Err(Failure::Expense);
        }
        if let Some(id) = m.category_id {
            if sqlx::query("SELECT id FROM finance_expense_categories WHERE business_id=? AND id=?")
                .bind(b)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
                .is_none()
            {
                m.category_id = None
            }
        }
    }
    if let Some(t) = m.terminal_id.filter(|v| *v > 0) {
        if sqlx::query("SELECT id FROM pos_terminals WHERE business_id=? AND id=?")
            .bind(b)
            .bind(t)
            .fetch_optional(&mut *conn)
            .await?
            .is_none()
        {
            return Err(Failure::Missing("Terminal not found"));
        }
    }
    use sqlx::Acquire;
    let mut tx = conn.begin().await?;
    if sqlx::query("SELECT id FROM pos_sessions WHERE id=? AND business_id=? AND staff_id=? AND status='open' AND (location_id IS NULL OR location_id=?) FOR SHARE")
        .bind(m.session_id).bind(b).bind(m.recorded_by_user_id).bind(loc).fetch_optional(&mut *tx).await?.is_none(){return Err(Failure::Missing("Session not found"))}
    let inserted=sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,client_entry_id,type,amount,currency,
        exchange_rate,server_exchange_rate,rate_flag,base_amount,base_currency,payment_method,category_id,from_place,from_place_id,to_place,to_place_id,
        customer_id,reference_number,receipt_name,attachment_url,description,reason,note,review_status,occurred_at)
        VALUES(?,?,?,?,?,?,?,?,?,?,?, ?,?,?,?,?,?,?, ?,?,?,?, ?,?,?,?,?,?,?,?,?)")
        .bind(b).bind(loc).bind(m.terminal_id).bind(m.session_id).bind(m.employee_id).bind(m.recorded_by_user_id).bind(m.pos_user_id).bind(&key)
        .bind(m.r#type).bind(amount.string()).bind(m.currency).bind(rate).bind(server).bind(flag).bind(converted).bind(quotes.base).bind(m.payment_method).bind(m.category_id)
        .bind(m.from_place).bind(m.from_place_id).bind(m.to_place).bind(m.to_place_id).bind(m.customer_id).bind(m.reference_number).bind(m.receipt_name)
        .bind(m.attachment_url).bind(m.description).bind(m.reason).bind(m.note).bind(m.review_status).bind(occurred.map(|at|at.naive_utc())).execute(&mut *tx).await;
    if let Err(e) = inserted {
        if !e
            .as_database_error()
            .is_some_and(|e| e.is_unique_violation())
        {
            return Err(Failure::Storage);
        }
        tx.rollback().await?;
        return Ok((
            existing(&mut conn, b, loc, &key)
                .await?
                .ok_or(Failure::Storage)?,
            true,
        ));
    }
    let stored = existing(&mut tx, b, loc, &key)
        .await?
        .ok_or(Failure::Storage)?;
    if posts {
        posting::publish(&mut tx, &stored, name, zone).await?
    }
    tx.commit().await?;
    Ok((stored, false))
}
