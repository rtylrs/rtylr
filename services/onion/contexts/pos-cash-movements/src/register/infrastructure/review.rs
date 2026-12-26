//! The Register entries a manager has not decided on. Finance holds the
//! decision on an expense and tells the till afterwards, so its word goes
//! before the entry's own status.

use super::{movement, SELECT};
use crate::register::{posting, CashMovement};
use sqlx::{MySqlPool, Row};

pub(in crate::register) const PAGE: usize = 50;

const WAITING: &str = "FROM pos_cash_movements m
    JOIN businesses b ON b.id=m.business_id
    LEFT JOIN finance_expenses e ON e.business_id=m.business_id
        AND e.source_type='pos_register_entry' AND e.source_id=m.id
    WHERE m.business_id=? AND m.branch_id=? AND m.type='expense' AND m.review_status='pending'
        AND COALESCE(e.review_status,'pending')='pending'";

pub(in crate::register) struct Waiting {
    pub entry: CashMovement,
    pub version: i32,
    pub employee: Option<String>,
    pub category: Option<String>,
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
    after: i64,
) -> sqlx::Result<(Vec<Waiting>, bool)> {
    let mut facts = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT m.id,COALESCE(e.review_version,0) version,
            (SELECT NULLIF(TRIM(u.name),'') FROM pos_users u
             WHERE u.business_id=m.business_id AND u.id=m.pos_user_id) employee,
            (SELECT c.name FROM finance_expense_categories c
             WHERE c.business_id=m.business_id AND c.id=m.category_id) category,
            (IF(e.id IS NULL,m.base_amount IS NULL OR m.base_currency<>m.currency,e.original_currency IS NOT NULL)
             AND COALESCE(e.currency,IF(m.base_amount IS NULL,m.currency,m.base_currency))
                <>COALESCE(NULLIF(UPPER(TRIM(b.currency)),''),'USD')) needs_rate,
            (EXISTS(SELECT 1 FROM pos_register_entry_items i WHERE i.business_id=m.business_id AND i.entry_id=m.id)
             OR EXISTS(SELECT 1 FROM pos_register_entry_links l WHERE l.business_id=m.business_id AND l.entry_id=m.id)) has_goods
         {WAITING} AND m.id>? ORDER BY m.id LIMIT ?"
    )))
    .bind(business)
    .bind(location)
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
    let page = entries
        .into_iter()
        .zip(facts)
        .map(|(row, fact)| {
            Ok(Waiting {
                entry: readable(row)?,
                version: fact.try_get("version")?,
                employee: fact.try_get("employee")?,
                category: fact.try_get("category")?,
                needs_rate: fact.try_get::<i64, _>("needs_rate")? != 0,
                has_goods: fact.try_get::<i64, _>("has_goods")? != 0,
            })
        })
        .collect::<sqlx::Result<Vec<_>>>()?;
    Ok((page, more))
}

/// How many entries wait for someone other than who recorded them.
pub(in crate::register) async fn waiting_for(
    pool: &MySqlPool,
    business: i64,
    location: i64,
    employee: i64,
    roster: Option<i64>,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) {WAITING} AND m.employee_id<>? AND NOT (m.pos_user_id<=>? AND m.pos_user_id IS NOT NULL)"
    )))
    .bind(business)
    .bind(location)
    .bind(employee)
    .bind(roster)
    .fetch_one(pool)
    .await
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
