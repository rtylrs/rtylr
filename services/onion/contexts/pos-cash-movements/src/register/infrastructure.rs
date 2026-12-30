use super::{application::SessionLocation, posting, CashMovement, CurrencyAmount, Failure};
use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat, Utc};
use onion_erp_suppliers::named::{self, NameLock};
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
    CAST(occurred_at AS DATETIME) occurrence_time,CAST(created_at AS DATETIME) creation_time,
    (SELECT s.name FROM erp_suppliers s WHERE s.business_id=m.business_id AND s.id=m.supplier_id) supplier_name,
    (SELECT k.record_id FROM pos_register_entry_links k WHERE k.business_id=m.business_id AND k.entry_id=m.id AND k.kind='finance_bill' ORDER BY k.id LIMIT 1) bill_id
    FROM pos_cash_movements m WHERE business_id=?";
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
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(b)
        .bind(session);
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

pub(super) mod review;
#[cfg(test)]
pub(super) mod safe_snapshot;
pub(super) mod void;

struct SafeConnection {
    conn: sqlx::pool::PoolConnection<sqlx::MySql>,
    isolation_pending: bool,
}

impl Drop for SafeConnection {
    fn drop(&mut self) {
        // Cancellation before BEGIN must not change the next borrower's isolation.
        if self.isolation_pending {
            self.conn.close_on_drop();
        }
    }
}

impl SafeConnection {
    async fn prepare(pool: &MySqlPool) -> sqlx::Result<Self> {
        let mut reader = Self {
            conn: pool.acquire().await?,
            isolation_pending: true,
        };
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *reader.conn)
            .await?;
        Ok(reader)
    }

    async fn begin(&mut self) -> sqlx::Result<sqlx::mysql::MySqlTransaction<'_>> {
        let tx = sqlx::Connection::begin(&mut *self.conn).await?;
        self.isolation_pending = false;
        Ok(tx)
    }
}

pub(super) async fn balances(
    pool: &MySqlPool,
    b: i64,
    loc: i64,
) -> sqlx::Result<Vec<(String, CurrencyAmount)>> {
    let mut connection = SafeConnection::prepare(pool).await?;
    let mut tx = connection.begin().await?;
    let mut balances = Vec::new();
    while read_balance_page(&mut tx, b, loc, &mut balances).await? {}
    tx.commit().await?;
    Ok(balances)
}

async fn read_balance_page(
    tx: &mut sqlx::mysql::MySqlTransaction<'_>,
    b: i64,
    loc: i64,
    balances: &mut Vec<(String, CurrencyAmount)>,
) -> sqlx::Result<bool> {
    const PAGE_SIZE: usize = 50;
    let after = balances.last().map(|(code, _)| code.as_str());
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT currency,
                    CAST(SUM(IF(to_place='safe' AND to_place_id=?,amount,0))
                       - SUM(IF(from_place='safe' AND from_place_id=?,amount,0)) AS CHAR)
             FROM pos_cash_movements
             WHERE business_id=? AND ((to_place='safe' AND to_place_id=?)
                                   OR (from_place='safe' AND from_place_id=?))
               AND (? IS NULL OR currency > ?)
             GROUP BY currency ORDER BY currency LIMIT ?",
    )
    .bind(loc)
    .bind(loc)
    .bind(b)
    .bind(loc)
    .bind(loc)
    .bind(after)
    .bind(after)
    .bind(PAGE_SIZE as i64)
    .fetch_all(&mut **tx)
    .await?;
    let full_page = rows.len() == PAGE_SIZE;
    for (code, raw) in rows {
        let amount = CurrencyAmount::parse(&raw).map_err(|error| sqlx::Error::ColumnDecode {
            index: "balance".into(),
            source: Box::new(error),
        })?;
        balances.push((code, amount));
    }
    Ok(full_page)
}

pub(super) async fn existing(
    conn: &mut MySqlConnection,
    b: i64,
    location: i64,
    key: &str,
) -> Result<Option<CashMovement>, Failure> {
    let Some(r) = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} AND client_entry_id=? LIMIT 1"
    )))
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
        void_of_id: r.try_get("void_of_id")?,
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
        supplier_id: r.try_get("supplier_id")?,
        supplier_name: r.try_get("supplier_name")?,
        purchase_order_id: None,
        items: Vec::new(),
        bill_id: r.try_get("bill_id")?,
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
/// Records an entry once. `due` is the due date a delivery on account was
/// given.
pub async fn record(
    pool: &MySqlPool,
    m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
    due: Option<NaiveDate>,
) -> Result<(CashMovement, bool), Failure> {
    let till = Till {
        occurred,
        policy: SessionLocation::Optional,
        due,
    };
    record_at(pool, m, amount, till).await
}

pub(super) async fn record_with_session_policy(
    pool: &MySqlPool,
    m: CashMovement,
    amount: CurrencyAmount,
    occurred: Option<DateTime<Utc>>,
    policy: SessionLocation,
) -> Result<(CashMovement, bool), Failure> {
    let till = Till {
        occurred,
        policy,
        due: None,
    };
    record_at(pool, m, amount, till).await
}

/// When and how an entry was made at the till.
struct Till {
    occurred: Option<DateTime<Utc>>,
    policy: SessionLocation,
    due: Option<NaiveDate>,
}

async fn record_at(
    pool: &MySqlPool,
    m: CashMovement,
    amount: CurrencyAmount,
    till: Till,
) -> Result<(CashMovement, bool), Failure> {
    let Some(name) = m.supplier_name.clone() else {
        let mut conn = pool.acquire().await?;
        return insert(&mut conn, m, amount, till).await;
    };
    // Held until the entry commits, so a supplier the entry adds is added once.
    let mut lock = NameLock::acquire(pool, m.business_id, &name).await?;
    let recorded = insert(lock.connection(), m, amount, till).await;
    let _ = lock.release().await;
    recorded
}

/// Keeps the supplier id when it is the business's own; otherwise the
/// supplier of the typed name, added when the business has none. Never
/// refuses the entry, which may have been made offline.
async fn supplier(conn: &mut MySqlConnection, m: &mut CashMovement) -> Result<(), Failure> {
    if let Some(id) = m.supplier_id {
        if named::name_of(&mut *conn, m.business_id, id)
            .await?
            .is_some()
        {
            return Ok(());
        }
        m.supplier_id = None;
    }
    if let Some(name) = &m.supplier_name {
        m.supplier_id = Some(named::find_or_add(conn, m.business_id, name, "").await?.0);
    }
    Ok(())
}
/// Whether the approver of an adjustment runs its drawer, so that someone else
/// has to approve it: the till is signed in with their account, or they made a
/// Register entry or a refund in the shift with their PIN. What they approved
/// before does not count.
async fn runs_drawer(conn: &mut MySqlConnection, m: &CashMovement) -> sqlx::Result<bool> {
    if m.recorded_by_user_id == Some(m.employee_id) {
        return Ok(true);
    }
    sqlx::query_scalar::<_, i64>(
        "SELECT EXISTS(SELECT 1 FROM pos_cash_movements e
                WHERE e.business_id=? AND e.session_id=? AND e.approved_by IS NULL
                  AND e.void_of_id IS NULL AND (e.employee_id=? OR e.pos_user_id=?))
             OR EXISTS(SELECT 1 FROM pos_refunds r
                JOIN pos_audit_log l ON l.business_id=r.business_id
                  AND l.history_key=CONCAT('order.refunded:',r.order_id,':',r.id)
                WHERE r.business_id=? AND r.session_id=?
                  AND (l.employee_id=? OR l.pos_user_id=?))",
    )
    .bind(m.business_id)
    .bind(m.session_id)
    .bind(m.employee_id)
    .bind(m.pos_user_id)
    .bind(m.business_id)
    .bind(m.session_id)
    .bind(m.employee_id)
    .bind(m.pos_user_id)
    .fetch_one(conn)
    .await
    .map(|found| found != 0)
}
async fn insert(
    mut conn: &mut MySqlConnection,
    mut m: CashMovement,
    amount: CurrencyAmount,
    Till {
        occurred,
        policy,
        due,
    }: Till,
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
    if m.r#type == "expense" || m.r#type == super::delivery::KIND {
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
    let mut tx = sqlx::Connection::begin(&mut *conn).await?;
    if let Some(terminal) = m.terminal_id {
        if sqlx::query(
            "SELECT id FROM pos_terminals WHERE business_id=? AND id=? AND branch_id=? FOR SHARE",
        )
        .bind(b)
        .bind(terminal)
        .bind(loc)
        .fetch_optional(&mut *tx)
        .await
        .inspect_err(|error| {
            eprintln!(
                "Failed to check terminal {terminal} at branch {loc} for business {b}: {error}"
            )
        })?
        .is_none()
        {
            return Err(Failure::Missing("Terminal not found"));
        }
    }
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
    if m.approved_by.is_some() && runs_drawer(&mut tx, &m).await? {
        return Err(Failure::OwnDrawer);
    }
    supplier(&mut *tx, &mut m).await?;
    let items = std::mem::take(&mut m.items);
    let order = m.purchase_order_id;
    let inserted=sqlx::query("INSERT INTO pos_cash_movements
        (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,client_entry_id,swap_key,type,amount,currency,
        exchange_rate,server_exchange_rate,rate_flag,base_amount,base_currency,payment_method,category_id,from_place,from_place_id,to_place,to_place_id,
        customer_id,reference_number,receipt_name,attachment_url,description,reason,note,review_status,approved_by,occurred_at,supplier_id)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?, ?,?,?,?,?,?,?, ?,?,?,?, ?,?,?,?,?,?,?,?,?,?,?)")
        .bind(b).bind(loc).bind(m.terminal_id).bind(m.session_id).bind(m.employee_id).bind(m.recorded_by_user_id).bind(m.pos_user_id).bind(&key).bind(&m.swap_key)
        .bind(m.r#type).bind(amount.string()).bind(m.currency).bind(rate).bind(server).bind(flag).bind(converted).bind(quotes.base).bind(m.payment_method).bind(m.category_id)
        .bind(m.from_place).bind(m.from_place_id).bind(m.to_place).bind(m.to_place_id).bind(m.customer_id).bind(m.reference_number).bind(m.receipt_name)
        .bind(m.attachment_url).bind(m.description).bind(m.reason).bind(m.note).bind(m.review_status).bind(m.approved_by).bind(occurred.map(|at|at.naive_utc())).bind(m.supplier_id).execute(&mut *tx).await;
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
    let mut stored = movement(
        sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
            .bind(b)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?,
    )?;
    let counted = super::goods::receive(&mut tx, &mut stored, &items, order).await?;
    if stored.r#type == super::delivery::KIND {
        let bill = super::delivery::Bill {
            amount,
            due,
            purchase_order: counted,
        };
        super::delivery::open_bill(&mut tx, &mut stored, bill, &name, &zone).await?;
    }
    if posts {
        posting::publish(&mut tx, &stored, name, zone).await?
    }
    // Only an adjustment has an approver when it is recorded.
    if stored.approved_by.is_some() {
        super::history::adjusted(&mut tx, &stored).await?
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
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} AND swap_key=? ORDER BY id LIMIT 2"
    )))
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
        let till = Till {
            occurred: at,
            policy: SessionLocation::Optional,
            due: None,
        };
        match insert(&mut tx, leg, amount, till).await {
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

pub(super) async fn review_till(
    pool: &MySqlPool,
    business: i64,
    device: i64,
    till: &super::domain::LegacyTill,
    policy: SessionLocation,
) -> sqlx::Result<bool> {
    let mut tx = pool.begin().await?;
    let allowed = lock_till(&mut tx, business, device, till, &policy).await?;
    tx.commit().await?;
    Ok(allowed)
}

// For sessions without a terminal, only an original device posting can establish it.
async fn lock_till(
    conn: &mut MySqlConnection,
    business: i64,
    device: i64,
    till: &super::domain::LegacyTill,
    policy: &SessionLocation,
) -> sqlx::Result<bool> {
    let id = sqlx::query_scalar::<_, i64>(
        "SELECT s.id FROM pos_terminals t
         JOIN pos_sessions s ON s.business_id=t.business_id
         WHERE t.business_id=? AND t.id=? AND t.branch_id=? AND t.is_active=TRUE
           AND s.id=? AND s.staff_id=?
           AND (s.location_id=t.branch_id OR (? AND s.location_id IS NULL))
           AND (s.terminal_id=t.id OR (s.terminal_id IS NULL AND EXISTS (
             SELECT 1 FROM pos_cash_movements m
             WHERE m.business_id=s.business_id AND m.session_id=s.id
               AND m.branch_id=t.branch_id AND m.terminal_id=t.id
               AND m.recorded_by_user_id=s.staff_id AND m.employee_id=s.staff_id
               AND m.client_entry_id IS NULL AND m.swap_key IS NULL AND m.pos_user_id IS NULL
               AND m.payment_method='cash' LIMIT 1
           ))) FOR SHARE",
    )
    .bind(business)
    .bind(till.terminal)
    .bind(till.branch)
    .bind(till.session)
    .bind(device)
    .bind(matches!(policy, SessionLocation::Optional))
    .fetch_optional(conn)
    .await?;
    Ok(id.is_some())
}

pub(super) async fn link_legacy(
    pool: &MySqlPool,
    business: i64,
    device: i64,
    manager: &onion_pos_orders::application::resume::Actor,
    link: &super::domain::LegacyLink,
    policy: SessionLocation,
) -> sqlx::Result<Option<bool>> {
    let mut retries = 0;
    loop {
        let result = link_once(pool, business, device, manager, link, &policy).await;
        let deadlock = result
            .as_ref()
            .err()
            .and_then(sqlx::Error::as_database_error)
            .and_then(|db| db.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>())
            .is_some_and(|db| db.number() == 1213);
        if !deadlock || retries == 2 {
            return result;
        }
        retries += 1;
        eprintln!("Retrying rolled back cash link after deadlock for business {business}");
        tokio::time::sleep(std::time::Duration::from_millis(5 * retries)).await;
    }
}

async fn link_once(
    pool: &MySqlPool,
    business: i64,
    device: i64,
    manager: &onion_pos_orders::application::resume::Actor,
    link: &super::domain::LegacyLink,
    policy: &SessionLocation,
) -> sqlx::Result<Option<bool>> {
    let mut tx = pool.begin().await?;
    if !lock_till(&mut tx, business, device, &link.till, policy).await? {
        return Ok(None);
    }
    let original = sqlx::query_as::<_, (String, String, String, Option<String>)>(
        "SELECT m.type, CAST(m.amount AS CHAR), m.currency, m.reason
         FROM pos_cash_movements m
         WHERE m.business_id=? AND m.session_id=? AND m.branch_id=?
           AND m.id=? AND m.terminal_id=? AND m.recorded_by_user_id=? AND m.employee_id=?
           AND m.client_entry_id IS NULL AND m.swap_key IS NULL AND m.pos_user_id IS NULL
           AND m.payment_method='cash' FOR UPDATE",
    )
    .bind(business)
    .bind(link.till.session)
    .bind(link.till.branch)
    .bind(link.movement)
    .bind(link.till.terminal)
    .bind(device)
    .bind(device)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((kind, amount, currency, reason)) = original else {
        return Ok(None);
    };
    let amount = CurrencyAmount::parse(&amount)
        .map_err(|_| sqlx::Error::Decode("invalid legacy cash amount".into()))?;
    if kind != link.kind
        || amount != link.amount
        || currency != link.currency
        || reason.as_ref() != Some(&link.reason)
    {
        return Ok(None);
    }
    let claims = LinkClaims::new(link);
    // Insert both claims in one statement so a collision cannot leave a partial link.
    let mut insert = sqlx::QueryBuilder::new(
        "INSERT INTO pos_audit_log (business_id,branch_id,session_id,terminal_id,
         recorded_by_user_id,employee_id,pos_user_id,action,entity_type,entity_id,details,history_key) ");
    insert.push_values(&claims.keys, |mut row, (key, action)| {
        row.push_bind(business)
            .push_bind(link.till.branch)
            .push_bind(link.till.session)
            .push_bind(link.till.terminal)
            .push_bind(device)
            .push_bind(manager.employee)
            .push_bind(manager.roster)
            .push_bind(*action)
            .push_bind("register_entry")
            .push_bind(link.movement)
            .push_bind(&claims.details)
            .push_bind(key);
    });
    let duplicate = match insert.build().execute(&mut *tx).await {
        Ok(_) => false,
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation()) =>
        {
            if !claims
                .matches(&mut tx, business, device, manager, link, policy)
                .await?
            {
                return Ok(None);
            }
            true
        }
        Err(error) => return Err(error),
    };
    tx.commit().await?;
    Ok(Some(duplicate))
}

struct LinkClaims {
    keys: [(String, &'static str); 2],
    details: serde_json::Value,
}

impl LinkClaims {
    fn new(link: &super::domain::LegacyLink) -> Self {
        let keys = [
            (
                format!("cash.legacy.movement:{}", link.movement),
                "cash.legacy.linked",
            ),
            (
                format!("cash.legacy.queue:{}", link.queue),
                "device.legacy.linked",
            ),
        ];
        let details = serde_json::json!({
            "queue_id":link.queue,"movement_id":link.movement,"type":link.kind,
            "amount":link.amount.format(3),"currency":link.currency,"reason":link.reason,
            "evidence":link.evidence,
        });

        Self { keys, details }
    }

    async fn matches(
        &self,
        conn: &mut MySqlConnection,
        business: i64,
        device: i64,
        manager: &onion_pos_orders::application::resume::Actor,
        link: &super::domain::LegacyLink,
        policy: &SessionLocation,
    ) -> sqlx::Result<bool> {
        let rows = sqlx::query_as::<_, (String, String, serde_json::Value)>(
            "SELECT a.history_key,a.action,a.details FROM pos_audit_log a
             JOIN pos_sessions s ON s.business_id=a.business_id AND s.id=a.session_id
             WHERE a.business_id=? AND a.history_key IN (?,?) AND a.branch_id=? AND a.session_id=?
               AND a.terminal_id=? AND a.recorded_by_user_id=? AND a.employee_id=? AND a.pos_user_id=?
               AND a.entity_type='register_entry' AND a.entity_id=? AND a.details IS NOT NULL
               AND s.staff_id=a.recorded_by_user_id
               AND (s.terminal_id IS NULL OR s.terminal_id=a.terminal_id)
               AND (s.location_id=a.branch_id OR (? AND s.location_id IS NULL))
             LIMIT 2 FOR SHARE",
        )
        .bind(business)
        .bind(&self.keys[0].0)
        .bind(&self.keys[1].0)
        .bind(link.till.branch)
        .bind(link.till.session)
        .bind(link.till.terminal)
        .bind(device)
        .bind(manager.employee)
        .bind(manager.roster)
        .bind(link.movement)
        .bind(matches!(policy, SessionLocation::Optional))
        .fetch_all(conn)
        .await?;
        Ok(self.keys.iter().all(|(key, action)| {
            rows.iter().any(|(stored, name, data)| {
                stored == key && name == action && data == &self.details
            })
        }))
    }
}

// Confirmation checks a committed pair on its original session, even if the terminal has moved.
pub(super) async fn confirm_legacy(
    pool: &MySqlPool,
    business: i64,
    device: i64,
    manager: &onion_pos_orders::application::resume::Actor,
    link: &super::domain::LegacyLink,
    policy: SessionLocation,
) -> sqlx::Result<bool> {
    let mut conn = pool.acquire().await?;
    LinkClaims::new(link)
        .matches(&mut conn, business, device, manager, link, &policy)
        .await
}
