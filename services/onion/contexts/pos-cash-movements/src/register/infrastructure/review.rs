//! The Register entries a manager has not decided on, and the decisions on
//! those that are not expenses. Finance holds the decision on an expense and
//! tells the till afterwards, so its word goes before the entry's own status.

use super::{
    movement,
    void::{deadlock, take_back, undone_by, Reversal},
    SELECT,
};
use crate::register::{history, posting, CashMovement, CurrencyAmount};
use sqlx::{MySqlConnection, MySqlPool, Row};

pub(in crate::register) const PAGE: usize = 50;
/// The entry_kind of decisions on Register entries.
const ENTRY: &str = "register_entry";

/// What waits at a location, of as many types as are bound after it.
fn waiting_sql(types: &[&str]) -> String {
    format!(
        "FROM pos_cash_movements m
    JOIN businesses b ON b.id=m.business_id
    LEFT JOIN finance_expenses e ON e.business_id=m.business_id
        AND e.source_type='pos_register_entry' AND e.source_id=m.id
    WHERE m.business_id=? AND m.branch_id=? AND m.type IN ({}) AND m.review_status='pending'
        AND COALESCE(e.review_status,'pending')='pending'",
        vec!["?"; types.len()].join(",")
    )
}

pub(in crate::register) struct Waiting {
    pub entry: CashMovement,
    /// The money that came in, when the entry is the way out of a swap.
    pub swap_in: Option<CashMovement>,
    pub version: i32,
    pub employee: Option<String>,
    pub category: Option<String>,
    pub customer: Option<String>,
    pub needs_rate: bool,
    pub has_goods: bool,
}

/// One entry of the business, recorded at that location.
pub(in crate::register) async fn entry(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    id: i64,
) -> sqlx::Result<Option<CashMovement>> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} AND branch_id=? AND id=?"
    )))
    .bind(business)
    .bind(location)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .map(readable)
    .transpose()
}

fn readable(row: sqlx::mysql::MySqlRow) -> sqlx::Result<CashMovement> {
    movement(row).map_err(|_| sqlx::Error::Protocol("unreadable register entry".into()))
}

/// The entries after `after`, oldest first: at most a page, and whether more
/// follow.
pub(in crate::register) async fn waiting(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    types: &[&'static str],
    after: i64,
) -> sqlx::Result<(Vec<Waiting>, bool)> {
    if types.is_empty() {
        return Ok((Vec::new(), false));
    }
    let from = waiting_sql(types);
    let sql = format!(
        "SELECT m.id,COALESCE(e.review_version,0) version,
            (SELECT NULLIF(TRIM(u.name),'') FROM pos_users u
             WHERE u.business_id=m.business_id AND u.id=m.pos_user_id) employee,
            (SELECT c.name FROM finance_expense_categories c
             WHERE c.business_id=m.business_id AND c.id=m.category_id) category,
            (SELECT NULLIF(TRIM(CONCAT(COALESCE(c.first_name,''),' ',COALESCE(c.last_name,''))),'') FROM crm_customers c
             WHERE c.business_id=m.business_id AND c.id=m.customer_id) customer,
            (m.type='expense' AND IF(e.id IS NULL,m.base_amount IS NULL OR m.base_currency<>m.currency,e.original_currency IS NOT NULL)
             AND COALESCE(e.currency,IF(m.base_amount IS NULL,m.currency,m.base_currency))
                <>COALESCE(NULLIF(UPPER(TRIM(b.currency)),''),'USD')) needs_rate,
            (EXISTS(SELECT 1 FROM pos_register_entry_items i WHERE i.business_id=m.business_id AND i.entry_id=m.id)
             OR EXISTS(SELECT 1 FROM pos_register_entry_links l WHERE l.business_id=m.business_id AND l.entry_id=m.id AND l.kind<>'finance_bill')) has_goods
         {from} AND m.id>? ORDER BY m.id LIMIT ?"
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(business)
        .bind(location);
    for kind in types {
        query = query.bind(kind);
    }
    let mut facts = query
        .bind(after)
        .bind(PAGE as i64 + 1)
        .fetch_all(pool)
        .await?;
    let more = facts.len() > PAGE;
    facts.truncate(PAGE);
    if facts.is_empty() {
        return Ok((Vec::new(), false));
    }
    let marks = vec!["?"; facts.len()].join(",");
    let sql = format!("{SELECT} AND id IN ({marks}) ORDER BY id");
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(business);
    for fact in &facts {
        query = query.bind(fact.try_get::<i64, _>("id")?);
    }
    let entries = query.fetch_all(pool).await?;
    if entries.len() != facts.len() {
        return Err(sqlx::Error::Protocol(
            "a register entry went missing".into(),
        ));
    }
    let entries = entries
        .into_iter()
        .map(readable)
        .collect::<sqlx::Result<Vec<_>>>()?;
    let mut incoming = swaps_in(pool, business, &entries).await?;
    let page = entries
        .into_iter()
        .zip(facts)
        .map(|(entry, fact)| {
            let leg = incoming
                .iter()
                .position(|leg| entry.r#type == "swap_out" && leg.swap_key == entry.swap_key);
            Ok(Waiting {
                swap_in: leg.map(|index| incoming.swap_remove(index)),
                entry,
                version: fact.try_get("version")?,
                employee: fact.try_get("employee")?,
                category: fact.try_get("category")?,
                customer: fact.try_get("customer")?,
                needs_rate: fact.try_get::<i64, _>("needs_rate")? != 0,
                has_goods: fact.try_get::<i64, _>("has_goods")? != 0,
            })
        })
        .collect::<sqlx::Result<Vec<_>>>()?;
    Ok((page, more))
}

/// The money that came in for each swap among the entries.
async fn swaps_in(
    pool: &MySqlPool,
    business: i64,
    entries: &[CashMovement],
) -> sqlx::Result<Vec<CashMovement>> {
    let keys: Vec<&str> = entries
        .iter()
        .filter(|entry| entry.r#type == "swap_out")
        .filter_map(|entry| entry.swap_key.as_deref())
        .collect();
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let marks = vec!["?"; keys.len()].join(",");
    let sql = format!("{SELECT} AND type='swap_in' AND swap_key IN ({marks})");
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(business);
    for key in keys {
        query = query.bind(key);
    }
    query
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(readable)
        .collect()
}

/// How many entries wait for someone other than who recorded them.
pub(in crate::register) async fn waiting_for(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    types: &[&'static str],
    employee: i64,
    roster: Option<i64>,
) -> sqlx::Result<i64> {
    if types.is_empty() {
        return Ok(0);
    }
    let from = waiting_sql(types);
    let sql = format!(
        "SELECT COUNT(*) {from} AND m.employee_id<>? AND NOT (m.pos_user_id<=>? AND m.pos_user_id IS NOT NULL)"
    );
    let mut query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(business)
        .bind(location);
    for kind in types {
        query = query.bind(kind);
    }
    query.bind(employee).bind(roster).fetch_one(pool).await
}

/// The Finance expense of an entry, filed now when the till could not do it
/// right after recording the entry. None once the cashier undid the entry: an
/// undone entry must not become an expense after all.
pub(in crate::register) async fn expense_of(
    pool: &MySqlPool,
    entry: &CashMovement,
) -> sqlx::Result<Option<i64>> {
    const FILED: &str = "SELECT id FROM finance_expenses
        WHERE business_id=? AND source_type='pos_register_entry' AND source_id=?";
    let filed = sqlx::query_scalar(FILED)
        .bind(entry.business_id)
        .bind(entry.id)
        .fetch_optional(pool)
        .await?;
    if filed.is_some() {
        return Ok(filed);
    }
    let mut tx = pool.begin().await?;
    // An undo changes this row too, so it comes either before this or after it.
    let status: String = sqlx::query_scalar(
        "SELECT review_status FROM pos_cash_movements WHERE business_id=? AND id=? FOR UPDATE",
    )
    .bind(entry.business_id)
    .bind(entry.id)
    .fetch_one(&mut *tx)
    .await?;
    if status == "voided" {
        return Ok(None);
    }
    posting::expense(&mut tx, entry).await?;
    // Reads what is there now: the worker may have filed it since this began.
    let filed = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("{FILED} FOR UPDATE")))
        .bind(entry.business_id)
        .bind(entry.id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(filed))
}

/// What Finance holds about an expense: status, version, who decided and why.
pub(in crate::register) async fn decision(
    pool: &MySqlPool,
    business: i64,
    expense: i64,
) -> sqlx::Result<(Option<String>, i32, Option<i64>, Option<String>)> {
    sqlx::query_as(
        "SELECT review_status,review_version,reviewed_by,review_reason FROM finance_expenses
         WHERE business_id=? AND id=?",
    )
    .bind(business)
    .bind(expense)
    .fetch_one(pool)
    .await
}

/// A decision on an entry that is not an expense.
pub(in crate::register) struct Decision<'a> {
    pub reject: bool,
    /// The review version the manager looked at.
    pub seen: i32,
    pub reason: Option<&'a str>,
    pub manager: i64,
    pub roster: Option<i64>,
    pub name: &'a str,
    /// The account the till is signed in with.
    pub device: i64,
}

#[derive(Debug)]
pub(in crate::register) enum Refusal {
    Missing,
    Undone,
    Decided,
    NotReviewed,
    Storage(sqlx::Error),
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error)
    }
}

/// Marks an entry, or both legs of a swap, as confirmed or rejected and returns
/// its status and version. A rejection takes the money back the way it came,
/// once. A confirmed entry can still be rejected; a rejected one stays so.
pub(in crate::register) async fn decide(
    pool: &MySqlPool,
    entry: &CashMovement,
    decision: &Decision<'_>,
) -> Result<(String, i32), Refusal> {
    let mut retries = 0;
    loop {
        let result = once(pool, entry, decision).await;
        let again = matches!(&result, Err(Refusal::Storage(error)) if deadlock(error));
        if retries == 2 || !again {
            return result;
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(5 * retries)).await;
    }
}

async fn once(
    pool: &MySqlPool,
    entry: &CashMovement,
    decision: &Decision<'_>,
) -> Result<(String, i32), Refusal> {
    let mut tx = pool.begin().await?;
    // The session before the entry, as an undo locks them. The close locks the
    // session for update, so a rejection is either in its count or after it.
    // Only locking reads until the entry is locked: everything read after that
    // is as it is now.
    let open = decision.reject && open_session(&mut tx, entry).await?;
    let entries = locked(&mut tx, entry).await?;
    let Some(main) = entries.iter().find(|locked| locked.id == entry.id) else {
        return Err(Refusal::Missing);
    };
    let (action, status) = if decision.reject {
        ("reject", "rejected")
    } else {
        ("confirm", "approved")
    };
    let version: i32 = sqlx::query_scalar(
        "SELECT review_version FROM pos_cash_movements WHERE business_id=? AND id=?",
    )
    .bind(entry.business_id)
    .bind(entry.id)
    .fetch_one(&mut *tx)
    .await?;
    let next = decision.seen.checked_add(1).ok_or(Refusal::Decided)?;
    let taken: Option<(String, Option<String>, i64)> = sqlx::query_as(
        "SELECT action,reason,actor_id FROM pos_register_entry_reviews
         WHERE business_id=? AND entry_kind=? AND entry_id=? AND review_version=?",
    )
    .bind(entry.business_id)
    .bind(ENTRY)
    .bind(entry.id)
    .bind(next)
    .fetch_optional(&mut *tx)
    .await?;
    let now = main.review_status.as_str();
    if let Some((was, why, by)) = taken {
        // The answer to the first try may have been lost on its way, and the
        // cashier may have undone the entry since.
        let mine = by == decision.manager && was == action && why.as_deref() == decision.reason;
        return if mine || now == "approved" && !decision.reject && was == action {
            Ok((now.into(), version))
        } else if now == "voided" {
            Err(Refusal::Undone)
        } else {
            Err(Refusal::Decided)
        };
    }
    let current = version == decision.seen;
    match now {
        "pending" if current => {}
        "approved" if current && decision.reject => {}
        // A server from before this marked it rejected and moved nothing.
        "rejected"
            if current
                && decision.reject
                && undone_by(&mut tx, entry.business_id, &entries)
                    .await?
                    .is_empty() => {}
        "voided" => return Err(Refusal::Undone),
        "none" => return Err(Refusal::NotReviewed),
        _ => return Err(Refusal::Decided),
    }
    let moved = if decision.reject {
        let back = Reversal {
            session: if open { entry.session_id } else { 0 },
            employee: decision.manager,
            device: decision.device,
            roster: decision.roster,
            key: None,
            reason: decision.reason.unwrap_or_default(),
            note: None,
            occurred: None,
        };
        take_back(&mut tx, &entries, &back)
            .await
            .map_err(|error| match error {
                sqlx::Error::RowNotFound => Refusal::Missing,
                other => other.into(),
            })?
    } else {
        Vec::new()
    };
    for leg in &entries {
        sqlx::query(
            "UPDATE pos_cash_movements
             SET review_status=?,reviewed_by=?,reviewed_at=UTC_TIMESTAMP(),review_version=?
             WHERE business_id=? AND id=?",
        )
        .bind(status)
        .bind(decision.manager)
        .bind(next)
        .bind(leg.business_id)
        .bind(leg.id)
        .execute(&mut *tx)
        .await?;
    }
    let amount = decision
        .reject
        .then(|| history::formatted(main.amount, 3))
        .transpose()?;
    sqlx::query(
        "INSERT INTO pos_register_entry_reviews(business_id,entry_kind,entry_id,review_version,action,reason,amount,currency,actor_id,created_at)
         VALUES(?,?,?,?,?,?,?,?,?,UTC_TIMESTAMP())",
    )
    .bind(entry.business_id)
    .bind(ENTRY)
    .bind(entry.id)
    .bind(next)
    .bind(action)
    .bind(decision.reason)
    .bind(&amount)
    .bind(amount.as_ref().map(|_| &main.currency))
    .bind(decision.manager)
    .execute(&mut *tx)
    .await?;
    let line = history::Reviewed {
        status,
        version: next,
        reason: decision.reason.unwrap_or_default(),
        manager: decision.manager,
        roster: decision.roster,
        name: decision.name,
        device: decision.device,
    };
    history::reviewed(&mut tx, &entries, &line).await?;
    for row in moved
        .iter()
        .filter(|row| row.from_place.as_deref() == Some("safe"))
    {
        let left = safe_balance(&mut tx, row).await?;
        if left.0 < 0 {
            history::safe_flagged(&mut tx, main, &line, &row.currency, left).await?;
        }
    }
    tx.commit().await?;
    Ok((status.into(), next))
}

/// Whether the drawer the entry was recorded in is still open.
async fn open_session(conn: &mut MySqlConnection, entry: &CashMovement) -> sqlx::Result<bool> {
    let open: Option<i64> = sqlx::query_scalar(
        "SELECT CAST(status='open' AS SIGNED) FROM pos_sessions
         WHERE id=? AND business_id=? FOR SHARE",
    )
    .bind(entry.session_id)
    .bind(entry.business_id)
    .fetch_optional(conn)
    .await?;
    Ok(open == Some(1))
}

/// What the safe this money left holds of its currency now.
async fn safe_balance(
    conn: &mut MySqlConnection,
    row: &CashMovement,
) -> sqlx::Result<CurrencyAmount> {
    let held: String = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(IF(to_place='safe' AND to_place_id=?,amount,0)
                                - IF(from_place='safe' AND from_place_id=?,amount,0)),0) AS CHAR)
         FROM pos_cash_movements
         WHERE business_id=? AND currency=? AND ((to_place='safe' AND to_place_id=?)
                                              OR (from_place='safe' AND from_place_id=?))",
    )
    .bind(row.from_place_id)
    .bind(row.from_place_id)
    .bind(row.business_id)
    .bind(&row.currency)
    .bind(row.from_place_id)
    .bind(row.from_place_id)
    .fetch_one(conn)
    .await?;
    CurrencyAmount::parse(&held)
        .map_err(|_| sqlx::Error::Protocol("unreadable safe balance".into()))
}

/// The entry, or both legs of a swap with the money that went out first. A
/// swap is locked by the same columns as an undo locks it.
async fn locked(
    conn: &mut MySqlConnection,
    entry: &CashMovement,
) -> Result<Vec<CashMovement>, Refusal> {
    let sql = |filter: &str| {
        sqlx::AssertSqlSafe(format!(
            "{SELECT} AND branch_id=? AND session_id=? AND {filter} ORDER BY id FOR UPDATE"
        ))
    };
    let (rows, legs) = if entry.r#type == "swap_out" {
        let key = entry.swap_key.as_deref().ok_or(Refusal::Missing)?;
        (
            sqlx::query(sql("swap_key=?"))
                .bind(entry.business_id)
                .bind(entry.branch_id)
                .bind(entry.session_id)
                .bind(key),
            2,
        )
    } else {
        (
            sqlx::query(sql("id=?"))
                .bind(entry.business_id)
                .bind(entry.branch_id)
                .bind(entry.session_id)
                .bind(entry.id),
            1,
        )
    };
    let mut entries = rows
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(readable)
        .collect::<sqlx::Result<Vec<_>>>()?;
    if entries.len() != legs {
        return Err(Refusal::Missing);
    }
    entries.sort_by_key(|leg| leg.id != entry.id);
    Ok(entries)
}
