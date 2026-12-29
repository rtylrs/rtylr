//! Undoes a Register entry in one transaction: the row that takes the money
//! back, the entry's own mark, its Finance expense, its History line and the
//! fact the journal is posted from are all written, or none of them is. A
//! manager's rejection takes the money back by the same rows and facts.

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
    let rejected = entries
        .iter()
        .any(|entry| entry.review_status == "rejected");
    if !saved.is_empty() {
        return Err(if rejected {
            Refusal::Rejected
        } else {
            Refusal::Undone
        });
    }
    if !open {
        return Err(Refusal::Closed);
    }
    // A manager's rejection is the last word, whatever it moved.
    if rejected {
        return Err(Refusal::Rejected);
    }
    for entry in &entries {
        if !undo::by_cashier(&entry.r#type) || has_goods(&mut tx, entry).await? {
            return Err(Refusal::Manager);
        }
        if entry.r#type == "expense" {
            void_expense(&mut tx, entry, &u.reason).await?;
        }
    }
    let back = Reversal {
        session: u.session,
        employee: u.employee,
        device: u.device,
        roster: u.roster,
        key: Some(&u.key),
        reason: &u.reason,
        note: u.note.as_deref(),
        occurred: u.occurred,
    };
    let rows = take_back(&mut tx, &entries, &back)
        .await
        .map_err(|error| match &error {
            sqlx::Error::RowNotFound => Refusal::Missing,
            // The entry is locked and has no undo yet, so only the key can clash.
            sqlx::Error::Database(db) if db.is_unique_violation() => Refusal::KeyUsed,
            _ => error.into(),
        })?;
    for entry in &entries {
        sqlx::query(
            "UPDATE pos_cash_movements SET review_status='voided' WHERE business_id=? AND id=?",
        )
        .bind(u.business)
        .bind(entry.id)
        .execute(&mut *tx)
        .await?;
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

/// The rows that already took the money of these entries back.
pub(super) async fn undone_by(
    conn: &mut MySqlConnection,
    business: i64,
    entries: &[CashMovement],
) -> sqlx::Result<Vec<CashMovement>> {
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
        .map(readable)
        .collect()
}

fn readable(row: sqlx::mysql::MySqlRow) -> sqlx::Result<CashMovement> {
    movement(row).map_err(|_| sqlx::Error::Protocol("unreadable register undo".into()))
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

/// Who takes an entry's money back, and where that counts.
pub(super) struct Reversal<'a> {
    /// The session whose drawer the money moves in, or 0 when the drawer of
    /// the entry has closed: its count stays as it was.
    pub session: i64,
    pub employee: i64,
    pub device: i64,
    pub roster: Option<i64>,
    pub key: Option<&'a str>,
    pub reason: &'a str,
    pub note: Option<&'a str>,
    pub occurred: Option<DateTime<Utc>>,
}

/// Takes the money of an entry, or of both legs of a swap, back the way it
/// came: one row each, and the fact Finance mirrors the entry's journal lines
/// from. The caller has locked the entries and checked that nobody did before.
pub(super) async fn take_back(
    conn: &mut MySqlConnection,
    entries: &[CashMovement],
    back: &Reversal<'_>,
) -> sqlx::Result<Vec<CashMovement>> {
    let first = entries.first().ok_or(sqlx::Error::RowNotFound)?;
    let (name, zone): (String, String) = sqlx::query_as(
        "SELECT l.name,COALESCE(b.timezone,'UTC') FROM pos_locations l
         JOIN businesses b ON b.id=l.business_id WHERE l.business_id=? AND l.id=?",
    )
    .bind(first.business_id)
    .bind(first.branch_id)
    .fetch_one(&mut *conn)
    .await?;
    let mut rows = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let row = insert(conn, back, entry, index == 0).await?;
        posting::undone(conn, &row, entry, &name, &zone).await?;
        rows.push(row);
    }
    Ok(rows)
}

async fn insert(
    conn: &mut MySqlConnection,
    back: &Reversal<'_>,
    entry: &CashMovement,
    keyed: bool,
) -> sqlx::Result<CashMovement> {
    let inserted = sqlx::query(
        "INSERT INTO pos_cash_movements
            (business_id,branch_id,terminal_id,session_id,employee_id,recorded_by_user_id,pos_user_id,client_entry_id,type,
             amount,currency,exchange_rate,server_exchange_rate,base_amount,base_currency,payment_method,
             from_place,from_place_id,to_place,to_place_id,reason,note,review_status,occurred_at,void_of_id)
         SELECT business_id,branch_id,terminal_id,?,?,?,?,?,'void',
             amount,currency,exchange_rate,server_exchange_rate,base_amount,base_currency,payment_method,
             to_place,to_place_id,from_place,from_place_id,?,?,'none',?,id
         FROM pos_cash_movements WHERE business_id=? AND id=?",
    )
    .bind(back.session)
    .bind(back.employee)
    .bind(back.device)
    .bind(back.roster)
    .bind(back.key.filter(|_| keyed))
    .bind(back.reason)
    .bind(back.note)
    .bind(back.occurred.map(|at| at.naive_utc()))
    .bind(entry.business_id)
    .bind(entry.id)
    .execute(&mut *conn)
    .await?;
    let row = sqlx::query(sqlx::AssertSqlSafe(format!("{SELECT} AND id=?")))
        .bind(entry.business_id)
        .bind(inserted.last_insert_id())
        .fetch_one(conn)
        .await?;
    readable(row)
}
