//! Undoes a Register entry in one transaction: the row that takes the money
//! back, the entry's own mark, its Finance expense, its History line and the
//! fact the journal is posted from are all written, or none of them is.

use super::{movement, SELECT};
use crate::register::{domain::undo, history, posting, CashMovement};
use chrono::{DateTime, Utc};
use sqlx::{mysql::MySqlDatabaseError, MySqlConnection, MySqlPool, Row};

pub(in crate::register) enum Target {
    /// The till's own id of one entry.
    Entry(String),
    /// The key both legs of a currency swap share.
    Swap(String),
}

pub(in crate::register) struct Undo {
    pub business: i64,
    pub branch: i64,
    pub session: i64,
    /// The account the till is signed in with, which opened the session.
    pub device: i64,
    pub employee: i64,
    pub roster: Option<i64>,
    pub key: String,
    pub target: Target,
    pub reason: String,
    pub note: Option<String>,
    pub occurred: Option<DateTime<Utc>>,
}

#[derive(Debug)]
pub(in crate::register) enum Refusal {
    Missing,
    NotYours,
    Undone,
    Closed,
    Manager,
    Rejected,
    KeyUsed,
    Storage(sqlx::Error),
}

impl From<sqlx::Error> for Refusal {
    fn from(error: sqlx::Error) -> Self {
        Self::Storage(error)
    }
}

impl Refusal {
    fn deadlock(&self) -> bool {
        matches!(self, Self::Storage(error) if deadlock(error))
    }
}

pub(super) fn deadlock(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|db| db.try_downcast_ref::<MySqlDatabaseError>())
        .is_some_and(|db| db.number() == 1213)
}

/// Returns the rows that undo the entry, and whether this key had already
/// recorded them.
pub(in crate::register) async fn undo(
    pool: &MySqlPool,
    request: &Undo,
) -> Result<(Vec<CashMovement>, bool), Refusal> {
    let mut retries = 0;
    loop {
        let result = once(pool, request).await;
        if retries == 2 || !result.as_ref().is_err_and(Refusal::deadlock) {
            return result;
        }
        retries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(5 * retries)).await;
    }
}

async fn once(pool: &MySqlPool, u: &Undo) -> Result<(Vec<CashMovement>, bool), Refusal> {
    let mut tx = pool.begin().await?;
    // The close locks this row for update, so an undo is either in its count
    // or refused.
    let open: bool = sqlx::query_scalar::<_, i64>(
        "SELECT CAST(status='open' AS SIGNED) FROM pos_sessions
         WHERE id=? AND business_id=? AND staff_id=?
           AND (location_id=? OR location_id IS NULL) FOR SHARE",
    )
    .bind(u.session)
    .bind(u.business)
    .bind(u.device)
    .bind(u.branch)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Refusal::Missing)?
        != 0;
    let entries = originals(&mut tx, u).await?;
    let saved = undone_by(&mut tx, u.business, &entries).await?;
    if saved
        .iter()
        .any(|row| row.client_entry_id.as_deref() == Some(u.key.as_str()))
    {
        return Ok((saved, true));
    }
    if !saved.is_empty() {
        return Err(Refusal::Undone);
    }
    if !open {
        return Err(Refusal::Closed);
    }
    for entry in &entries {
        if !undo::by_cashier(&entry.r#type) || has_goods(&mut tx, entry).await? {
            return Err(Refusal::Manager);
        }
        // A rejected payout has moved its money in the journal, which an undo
        // would move a second time.
        if entry.r#type == "cash_out" && entry.review_status == "rejected" {
            return Err(Refusal::Rejected);
        }
        if entry.r#type == "expense" {
            void_expense(&mut tx, entry, &u.reason).await?;
        }
    }
    let (name, zone): (String, String) = sqlx::query_as(
        "SELECT l.name,COALESCE(b.timezone,'UTC') FROM pos_locations l
         JOIN businesses b ON b.id=l.business_id WHERE l.business_id=? AND l.id=?",
    )
    .bind(u.business)
    .bind(u.branch)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Refusal::Missing)?;
    let mut rows = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let row = insert(&mut tx, u, entry, index == 0).await?;
        posting::undone(&mut tx, &row, entry, &name, &zone).await?;
        rows.push(row);
    }
    history::voided(&mut tx, &entries, u.device, &u.reason, u.note.as_deref()).await?;
    tx.commit().await?;
    Ok((rows, false))
}

/// The entry, or the two legs of a swap, locked in the order they were made.
async fn originals(conn: &mut MySqlConnection, u: &Undo) -> Result<Vec<CashMovement>, Refusal> {
    let (column, key, legs) = match &u.target {
        Target::Entry(key) => ("client_entry_id", key, 1),
        Target::Swap(key) => ("swap_key", key, 2),
    };
    let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
        "{SELECT} AND branch_id=? AND session_id=? AND {column}=? ORDER BY id FOR UPDATE"
    )))
    .bind(u.business)
    .bind(u.branch)
    .bind(u.session)
    .bind(key)
    .fetch_all(conn)
    .await?;
    let entries = rows
        .into_iter()
        .map(movement)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| sqlx::Error::Protocol("unreadable register entry".into()))?;
    if entries.len() != legs {
        return Err(Refusal::Missing);
    }
    if entries
        .iter()
        .any(|entry| entry.employee_id != u.employee || entry.pos_user_id != u.roster)
    {
        return Err(Refusal::NotYours);
    }
    Ok(entries)
}

async fn undone_by(
    conn: &mut MySqlConnection,
    business: i64,
    entries: &[CashMovement],
) -> Result<Vec<CashMovement>, Refusal> {
    let marks = vec!["?"; entries.len()].join(",");
    let sql = format!("{SELECT} AND void_of_id IN ({marks}) ORDER BY id");
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(business);
    for entry in entries {
        query = query.bind(entry.id);
    }
    query
        .fetch_all(conn)
        .await?
        .into_iter()
        .map(movement)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| sqlx::Error::Protocol("unreadable register undo".into()).into())
}

/// Goods that came with an entry moved stock and orders, which an undo at the
/// till does not take back.
async fn has_goods(conn: &mut MySqlConnection, e: &CashMovement) -> sqlx::Result<bool> {
    sqlx::query_scalar::<_, i64>(
        "SELECT EXISTS(SELECT 1 FROM pos_register_entry_items WHERE business_id=? AND entry_id=?)
             OR EXISTS(SELECT 1 FROM pos_register_entry_links WHERE business_id=? AND entry_id=?)",
    )
    .bind(e.business_id)
    .bind(e.id)
    .bind(e.business_id)
    .bind(e.id)
    .fetch_one(conn)
    .await
    .map(|found| found != 0)
}

/// Takes the entry's expense out of Finance. A manager's review locks the same
/// row, so a rejection and an undo can never both count. The review version
/// stays: each version needs a review of its own to be delivered to the till.
async fn void_expense(
    conn: &mut MySqlConnection,
    entry: &CashMovement,
    reason: &str,
) -> Result<(), Refusal> {
    // The till records the expense after its entry, so it may be missing still.
    posting::expense(&mut *conn, entry).await?;
    let row = sqlx::query(
        "SELECT id,review_status FROM finance_expenses
         WHERE business_id=? AND source_type='pos_register_entry' AND source_id=? FOR UPDATE",
    )
    .bind(entry.business_id)
    .bind(entry.id)
    .fetch_one(&mut *conn)
    .await?;
    if !matches!(
        row.try_get::<Option<String>, _>("review_status")?
            .as_deref(),
        Some("pending" | "approved")
    ) {
        return Err(Refusal::Rejected);
    }
    sqlx::query(
        "UPDATE finance_expenses SET status='rejected',review_status='voided',review_reason=?
         WHERE business_id=? AND id=?",
    )
    .bind(reason)
    .bind(entry.business_id)
    .bind(row.try_get::<i64, _>("id")?)
    .execute(conn)
    .await?;
    Ok(())
}

/// Records the row that takes the entry's money back the way it came, and
/// marks the entry as undone.
async fn insert(
    conn: &mut MySqlConnection,
    u: &Undo,
    entry: &CashMovement,
    keyed: bool,
) -> Result<CashMovement, Refusal> {
    let inserted = sqlx::query(
        "INSERT INTO pos_cash_movements
            (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,client_entry_id,type,
             amount,currency,exchange_rate,server_exchange_rate,base_amount,base_currency,payment_method,
             from_place,from_place_id,to_place,to_place_id,reason,note,review_status,occurred_at,void_of_id)
         SELECT business_id,branch_id,terminal_id,session_id,?,?,?,?,'void',
             amount,currency,exchange_rate,server_exchange_rate,base_amount,base_currency,payment_method,
             to_place,to_place_id,from_place,from_place_id,?,?,'none',?,id
         FROM pos_cash_movements WHERE business_id=? AND id=?",
    )
    .bind(u.employee)
    .bind(u.device)
    .bind(u.roster)
    .bind(keyed.then_some(&u.key))
    .bind(&u.reason)
    .bind(&u.note)
    .bind(u.occurred.map(|at| at.naive_utc()))
    .bind(u.business)
    .bind(entry.id)
    .execute(&mut *conn)
    .await
    .map_err(|error| {
        // The entry is locked and has no undo yet, so only the key can clash.
        if error
            .as_database_error()
            .is_some_and(|db| db.is_unique_violation())
        {
            Refusal::KeyUsed
        } else {
            error.into()
        }
    })?;
    sqlx::query(
        "UPDATE pos_cash_movements SET review_status='voided' WHERE business_id=? AND id=?",
    )
    .bind(u.business)
    .bind(entry.id)
    .execute(&mut *conn)
    .await?;
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
        .bind(u.business)
        .bind(inserted.last_insert_id())
        .fetch_one(conn)
        .await?;
    movement(row).map_err(|_| sqlx::Error::Protocol("unreadable register undo".into()).into())
}
