use super::{application::SessionLocation, posting, CashMovement, CurrencyAmount, Failure};
use chrono::{DateTime, NaiveDateTime, SecondsFormat, Utc};
use onion_platform::auth::PosLocationScope;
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
const SELECT:&str="SELECT m.*,CAST(amount AS CHAR) amt,CAST(exchange_rate AS CHAR) rate,CAST(server_exchange_rate AS CHAR) server_rate,CAST(base_amount AS CHAR) base_amt,
    CAST(occurred_at AS DATETIME) occurrence_time,CAST(created_at AS DATETIME) creation_time FROM pos_cash_movements m WHERE business_id=?";
pub(super) async fn list(
    pool: &MySqlPool,
    b: i64,
    session: i64,
    scope: PosLocationScope,
) -> sqlx::Result<Vec<CashMovement>> {
    let mut sql = format!("{SELECT} AND session_id=?");
    let ids = match scope {
        PosLocationScope::BusinessWide => Vec::new(),
        PosLocationScope::Restricted(ids) => {
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            sql.push_str(" AND branch_id IN (");
            sql.push_str(&vec!["?"; ids.len()].join(","));
            sql.push(')');
            ids
        }
    };
    sql.push_str(" ORDER BY created_at DESC LIMIT 200");
    let mut query = sqlx::query(&sql).bind(b).bind(session);
    for id in ids {
        query = query.bind(id);
    }
    query
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|row| {
            // Older tables can lack a branch. The wire field is a required integer.
            let branch = row
                .try_get::<Option<i64>, _>("branch_id")?
                .unwrap_or_default();
            movement_at(row, branch)
        })
        .collect()
}
pub(super) async fn balances(
    pool: &MySqlPool,
    b: i64,
    loc: i64,
) -> Result<Vec<(String, CurrencyAmount)>, Failure> {
    let rows=sqlx::query_as::<_,(String,String)>("SELECT currency,CAST(SUM(IF(to_place='safe' AND to_place_id=?,amount,0))-SUM(IF(from_place='safe' AND from_place_id=?,amount,0)) AS CHAR)
        FROM pos_cash_movements WHERE business_id=? AND ((to_place='safe' AND to_place_id=?) OR (from_place='safe' AND from_place_id=?)) GROUP BY currency ORDER BY currency LIMIT 50")
        .bind(loc).bind(loc).bind(b).bind(loc).bind(loc).fetch_all(pool).await?;
    rows.into_iter()
        .map(|(code, raw)| {
            Ok((
                code,
                CurrencyAmount::parse(&raw).map_err(|_| Failure::Storage)?,
            ))
        })
        .collect()
}
pub(super) async fn existing(
    conn: &mut MySqlConnection,
    b: i64,
    location: i64,
    key: &str,
) -> Result<Option<CashMovement>, Failure> {
    let Some(r) = sqlx::query(&format!("{SELECT} AND client_entry_id=? LIMIT 1"))
        .bind(b)
        .bind(key)
        .fetch_optional(conn)
        .await?
    else {
        return Ok(None);
    };
    if r.try_get::<i64, _>("branch_id")? != location {
        return Err(Failure::Missing("Register entry not found"));
    }
    movement(r).map(Some)
}
fn movement(r: sqlx::mysql::MySqlRow) -> Result<CashMovement, Failure> {
    let branch = r.try_get("branch_id")?;
    movement_at(r, branch).map_err(Failure::from)
}
fn movement_at(r: sqlx::mysql::MySqlRow, branch_id: i64) -> sqlx::Result<CashMovement> {
    let code: String = r.try_get("currency")?;
    let base: String = r.try_get("base_currency")?;
    let amount = |key: &str| {
        r.try_get::<Option<String>, _>(key)?
            .map(|s| {
                CurrencyAmount::parse(&s)
                    .map(|a| a.float64())
                    .map_err(|error| sqlx::Error::ColumnDecode {
                        index: key.to_owned(),
                        source: Box::new(error),
                    })
            })
            .transpose()
    };
    let rate = |key: &str| {
        r.try_get::<Option<String>, _>(key)
            .map(|v| v.map(|s| s.trim_end_matches('0').trim_end_matches('.').to_owned()))
    };
    Ok(CashMovement {
        id: r.try_get("id")?,
        business_id: r.try_get("business_id")?,
        branch_id,
        terminal_id: r.try_get("terminal_id")?,
        session_id: r.try_get("session_id")?,
        employee_id: r.try_get("employee_id")?,
        pos_user_id: r.try_get("pos_user_id")?,
        recorded_by_user_id: r.try_get("recorded_by_user_id")?,
        client_entry_id: r.try_get("client_entry_id")?,
        swap_key: r.try_get("swap_key")?,
        r#type: r.try_get("type")?,
        customer_id: r.try_get("customer_id")?,
        amount: amount("amt")?.ok_or_else(|| sqlx::Error::ColumnDecode {
            index: "amt".into(),
            source: "missing movement amount".into(),
        })?,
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
        from_place: r
            .try_get::<Option<String>, _>("from_place")?
            .filter(|v| !v.is_empty()),
        from_place_id: r.try_get("from_place_id")?,
        to_place: r
            .try_get::<Option<String>, _>("to_place")?
            .filter(|v| !v.is_empty()),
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
            .try_get::<Option<NaiveDateTime>, _>("occurrence_time")?
            .map(timestamp),
        created_at: r
            .try_get::<Option<NaiveDateTime>, _>("creation_time")?
            .map(timestamp)
            .unwrap_or_else(|| "0001-01-01T00:00:00Z".into()),
    })
}

enum WriteSource {
    Register,
    Legacy(SessionLocation),
}

pub async fn record(
    pool: &MySqlPool,
    m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
) -> Result<(CashMovement, bool), Failure> {
    let mut conn = pool.acquire().await?;
    insert(&mut conn, m, amount, occurred, WriteSource::Register).await
}

pub(super) async fn record_with_session_policy(
    pool: &MySqlPool,
    m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
    policy: SessionLocation,
) -> Result<(CashMovement, bool), Failure> {
    let mut conn = pool.acquire().await?;
    insert(&mut conn, m, amount, occurred, WriteSource::Legacy(policy)).await
}
async fn insert(
    mut conn: &mut MySqlConnection,
    mut m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
    source: WriteSource,
) -> Result<(CashMovement, bool), Failure> {
    let b = m.business_id;
    let loc = m.branch_id;
    let key = m.client_entry_id.clone();
    if let Some(key) = &key {
        if let Some(found) = existing(&mut conn, b, loc, key).await? {
            return Ok((found, true));
        }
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
    if let (WriteSource::Register, Some(t)) = (&source, m.terminal_id.filter(|v| *v > 0)) {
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
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    let policy = if let WriteSource::Legacy(policy) = source {
        let terminal = m
            .terminal_id
            .ok_or(Failure::Missing("Terminal not found"))?;
        if sqlx::query(
            "SELECT id FROM pos_terminals WHERE business_id=? AND id=? AND branch_id=? FOR SHARE",
        )
        .bind(b)
        .bind(terminal)
        .bind(loc)
        .fetch_optional(&mut *tx)
        .await
        .inspect_err(|error| {
            eprintln!("Failed to check cash terminal {terminal} at branch {loc} for business {b}: {error}")
        })?
        .is_none()
        {
            return Err(Failure::Missing("Terminal not found"));
        }
        policy
    } else {
        SessionLocation::Optional
    };
    if sqlx::query(
        "SELECT id FROM pos_sessions
         WHERE id=? AND business_id=? AND staff_id=? AND status='open'
           AND (location_id=? OR (? AND location_id IS NULL)) FOR SHARE",
    )
    .bind(m.session_id)
    .bind(b)
    .bind(m.recorded_by_user_id)
    .bind(loc)
    .bind(matches!(policy, SessionLocation::Optional))
    .fetch_optional(&mut *tx)
    .await
    .inspect_err(|error| {
        eprintln!(
            "Failed to check cash session {} for business {b}: {error}",
            m.session_id
        )
    })?
    .is_none()
    {
        return Err(Failure::Missing("Session not found"));
    }
    let inserted=sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,client_entry_id,swap_key,type,amount,currency,
        exchange_rate,server_exchange_rate,rate_flag,base_amount,base_currency,payment_method,category_id,from_place,from_place_id,to_place,to_place_id,
        customer_id,reference_number,receipt_name,attachment_url,description,reason,note,review_status,approved_by,occurred_at)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?, ?,?,?,?,?,?,?, ?,?,?,?, ?,?,?,?,?,?,?,?,?,?)")
        .bind(b).bind(loc).bind(m.terminal_id).bind(m.session_id).bind(m.employee_id).bind(m.recorded_by_user_id).bind(m.pos_user_id).bind(&key).bind(&m.swap_key)
        .bind(m.r#type).bind(amount.string()).bind(m.currency).bind(rate).bind(server).bind(flag).bind(converted).bind(quotes.base).bind(m.payment_method).bind(m.category_id)
        .bind(m.from_place).bind(m.from_place_id).bind(m.to_place).bind(m.to_place_id).bind(m.customer_id).bind(m.reference_number).bind(m.receipt_name)
        .bind(m.attachment_url).bind(m.description).bind(m.reason).bind(m.note).bind(m.review_status).bind(m.approved_by).bind(occurred.map(|at|at.naive_utc())).execute(&mut *tx).await;
    let id = match inserted {
        Ok(result) => result.last_insert_id(),
        Err(e) => {
            if !e
                .as_database_error()
                .is_some_and(|e| e.is_unique_violation())
            {
                return Err(Failure::Storage);
            }
            tx.rollback().await?;
            if m.swap_key.is_some() {
                return Err(Failure::Duplicate);
            }
            return Ok((
                existing(&mut conn, b, loc, key.as_deref().ok_or(Failure::Storage)?)
                    .await?
                    .ok_or(Failure::Storage)?,
                true,
            ));
        }
    };
    let stored = movement(
        sqlx::query(&format!("{SELECT} AND id=?"))
            .bind(b)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?,
    )?;
    if posts {
        posting::publish(&mut tx, &stored, name, zone).await?
    }
    tx.commit().await?;
    Ok((stored, false))
}

async fn stored_swap(
    conn: &mut MySqlConnection,
    b: i64,
    loc: i64,
    session: i64,
    key: &str,
) -> Result<Option<[CashMovement; 2]>, Failure> {
    let rows = sqlx::query(&format!("{SELECT} AND swap_key=? ORDER BY id LIMIT 2"))
        .bind(b)
        .bind(key)
        .fetch_all(conn)
        .await?;
    if rows.is_empty() {
        return Ok(None);
    }
    let missing = || Failure::Missing("Register entry not found");
    let mut out = None;
    let mut incoming = None;
    for row in rows {
        let e = movement(row)?;
        if e.branch_id != loc || e.session_id != session {
            return Err(missing());
        }
        match e.r#type.as_str() {
            "swap_out" => out = Some(e),
            "swap_in" => incoming = Some(e),
            _ => return Err(missing()),
        }
    }
    Ok(Some([
        out.ok_or_else(missing)?,
        incoming.ok_or_else(missing)?,
    ]))
}
pub async fn swap(
    pool: &MySqlPool,
    legs: [(CashMovement, CurrencyAmount); 2],
    at: Option<DateTime<Utc>>,
) -> Result<([CashMovement; 2], bool), Failure> {
    let first = &legs[0].0;
    let (b, loc, session) = (first.business_id, first.branch_id, first.session_id);
    let key = first.swap_key.clone().ok_or(Failure::Invalid)?;
    let mut conn = pool.acquire().await?;
    if let Some(saved) = stored_swap(&mut conn, b, loc, session, &key).await? {
        return Ok((saved, true));
    }
    use sqlx::Acquire;
    let mut tx = conn.begin().await?;
    for (leg, amount) in legs {
        match insert(&mut tx, leg, amount, at, WriteSource::Register).await {
            Ok(_) => (),
            Err(Failure::Duplicate) => {
                tx.rollback().await?;
                return Ok((
                    stored_swap(&mut conn, b, loc, session, &key)
                        .await?
                        .ok_or(Failure::Missing("Register entry not found"))?,
                    true,
                ));
            }
            Err(e) => return Err(e),
        }
    }
    let saved = stored_swap(&mut tx, b, loc, session, &key)
        .await?
        .ok_or(Failure::Storage)?;
    tx.commit().await?;
    Ok((saved, false))
}
