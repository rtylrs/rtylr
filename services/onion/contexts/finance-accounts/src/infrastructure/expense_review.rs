//! What a manager's review of a till expense does to the journal. Rejecting
//! moves the money from the cost it was posted to into the amounts to recover,
//! settling brings it back into an asset account, and writing it off turns it
//! into a loss. Confirming and correcting change no amount, currency or place,
//! so they post nothing.

use super::register::{
    ensure_ledger_accounts, ensure_register_account, parse_thousandths, post_journal_entry,
    posted_lines, replay_dispatched, JournalEntry, JournalLine, ReplayOutcome,
};
use chrono::NaiveDateTime;
use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::{mysql::MySqlRow, MySqlPool, Row};
use std::sync::Arc;

pub const FACT_TYPE: &str = "finance_register_expense_reviewed";
const SOURCE: &str = "finance_expense_review";
const ENTRY: &str = "pos_register_entry";

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct ReviewedExpense {
    action: String,
    review_event_id: i64,
}

struct Review {
    id: i64,
    business_id: i64,
    expense_id: i64,
    review_version: i32,
    action: String,
    /// What left the drawer, in the currency it left in.
    amount: String,
    currency: String,
    account_id: Option<i64>,
    reviewed_at: NaiveDateTime,
    entry_id: i64,
    expense: String,
    timezone: String,
}

fn from_row(row: MySqlRow) -> sqlx::Result<Review> {
    Ok(Review {
        id: row.try_get(0)?,
        business_id: row.try_get(1)?,
        expense_id: row.try_get(2)?,
        review_version: row.try_get(3)?,
        action: row.try_get(4)?,
        amount: row.try_get(5)?,
        currency: row.try_get(6)?,
        account_id: row.try_get(7)?,
        reviewed_at: row.try_get(8)?,
        entry_id: row.try_get(9)?,
        expense: row.try_get(10)?,
        timezone: row.try_get(11)?,
    })
}

const REVIEWS: &str = "SELECT v.id, v.business_id, v.expense_id, v.review_version, v.action, \
        CAST(v.amount AS CHAR), v.currency, v.account_id, CAST(v.created_at AS DATETIME), e.source_id, e.description, \
        COALESCE(b.timezone, '') \
     FROM finance_expense_review_events v \
     JOIN finance_expenses e ON e.business_id = v.business_id AND e.id = v.expense_id \
        AND e.source_type = 'pos_register_entry' AND e.source_id IS NOT NULL \
     LEFT JOIN businesses b ON b.id = v.business_id \
     WHERE v.business_id = ?";

async fn review(pool: &MySqlPool, business_id: i64, id: i64) -> Result<Review, String> {
    sqlx::query(sqlx::AssertSqlSafe(format!("{REVIEWS} AND v.id = ?")))
        .bind(business_id)
        .bind(id)
        .try_map(from_row)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("expense review {id} of business {business_id} is not recorded"))
}

/// The rejection a settled or written off expense ends.
async fn rejection_before(pool: &MySqlPool, ending: &Review) -> Result<Review, String> {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "{REVIEWS} AND v.expense_id = ? AND v.action = 'reject' AND v.review_version < ? \
         ORDER BY v.review_version DESC LIMIT 1"
    )))
    .bind(ending.business_id)
    .bind(ending.expense_id)
    .bind(ending.review_version)
    .try_map(from_row)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| {
        format!(
            "expense review {} of business {} ends no rejection",
            ending.id, ending.business_id
        )
    })
}

/// The day of the review where the business is.
fn day(review: &Review) -> String {
    let zone = review
        .timezone
        .trim()
        .parse::<chrono_tz::Tz>()
        .unwrap_or(chrono_tz::UTC);
    review
        .reviewed_at
        .and_utc()
        .with_timezone(&zone)
        .date_naive()
        .to_string()
}

async fn post(
    pool: &MySqlPool,
    review: &Review,
    what: &str,
    lines: &[JournalLine],
) -> Result<bool, String> {
    post_journal_entry(
        pool,
        &JournalEntry {
            business_id: review.business_id,
            source_type: SOURCE,
            source_id: review.id,
            day: &day(review),
            description: &format!("{what}: {}", review.expense),
        },
        lines,
    )
    .await
}

fn debit(account_id: i64, amount: i64) -> JournalLine {
    JournalLine {
        account_id,
        debit: amount,
        credit: 0,
    }
}

fn credit(account_id: i64, amount: i64) -> JournalLine {
    JournalLine {
        account_id,
        debit: 0,
        credit: amount,
    }
}

/// Whether the till sent this entry to Finance, which it does only while the
/// Register is on. Its fact may still be in the till's outbox.
pub(super) async fn was_published(
    pool: &MySqlPool,
    business_id: i64,
    entry_id: i64,
) -> Result<bool, String> {
    sqlx::query_scalar::<_, i64>(
        "SELECT EXISTS(SELECT 1 FROM platform_events WHERE business_id = ? \
            AND event_type = 'pos_register_entry_recorded' AND subject_type = ? AND subject_id = ?) \
          OR EXISTS(SELECT 1 FROM pos_outbox WHERE business_id = ? \
            AND event_type = 'pos_register_entry_recorded' AND subject_type = ? AND subject_id = ?)",
    )
    .bind(business_id)
    .bind(ENTRY)
    .bind(entry_id)
    .bind(business_id)
    .bind(ENTRY)
    .bind(entry_id)
    .fetch_one(pool)
    .await
    .map(|found| found != 0)
    .map_err(|error| error.to_string())
}

/// Takes the cost back out of exactly the accounts the entry debited.
async fn post_rejection(pool: &MySqlPool, review: &Review) -> Result<bool, String> {
    let (b, entry_id) = (review.business_id, review.entry_id);
    let costs: Vec<JournalLine> = posted_lines(pool, b, ENTRY, entry_id)
        .await?
        .into_iter()
        .filter(|line| line.debit > 0)
        .collect();
    if costs.is_empty() {
        if was_published(pool, b, entry_id).await? {
            return Err(format!(
                "register entry {entry_id} of business {b} is not in the journal yet, so its rejection waits"
            ));
        }
        return Ok(false);
    }
    let amount = costs.iter().map(|line| line.debit).sum();
    if amount != parse_thousandths(&review.amount)? {
        return Err(format!(
            "register entry {entry_id} of business {b} is not in the journal for the {} {} that were paid",
            review.currency, review.amount
        ));
    }
    let to_recover =
        ensure_register_account(pool, b, b, &review.currency, "to_recover", 0, "").await?;
    let mut lines = vec![debit(to_recover, amount)];
    lines.extend(costs.iter().map(|line| credit(line.account_id, line.debit)));
    post(pool, review, "Register expense rejected", &lines).await
}

/// The account a settled expense came back to. It may have been closed or
/// changed since the manager chose it, even into one the Register keeps for
/// its own postings. The settlement is final by then, so the
/// money goes to Cash, where it can be seen and moved, and not nowhere.
async fn settled_account(pool: &MySqlPool, review: &Review) -> Result<i64, String> {
    let b = review.business_id;
    if let Some(account) = review.account_id {
        let chosen = sqlx::query_scalar(
            "SELECT id FROM finance_accounts WHERE business_id = ? AND id = ? AND type = 'asset' \
             AND is_active = TRUE AND COALESCE(NULLIF(TRIM(currency), ''), 'USD') = ? \
             AND TRIM(COALESCE(code, '')) NOT IN ('1090', '1210') \
             AND TRIM(COALESCE(code, '')) NOT LIKE '1050-%' \
             AND TRIM(COALESCE(code, '')) NOT LIKE '1060-%'",
        )
        .bind(b)
        .bind(account)
        .bind(&review.currency)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
        if let Some(id) = chosen {
            return Ok(id);
        }
        eprintln!(
            "finance: account {account} of business {b} can no longer take the money of expense review {}, so it goes to Cash",
            review.id
        );
    }
    Ok(ensure_ledger_accounts(pool, b, b, &review.currency).await?[0])
}

/// Clears what the rejection left to recover. A rejection that posted nothing,
/// because the entry never reached Finance, leaves nothing to clear.
async fn post_ending(pool: &MySqlPool, review: &Review) -> Result<bool, String> {
    let b = review.business_id;
    let rejection = rejection_before(pool, review).await?;
    post_rejection_once(pool, &rejection).await?;
    let Some(to_recover) = posted_lines(pool, b, SOURCE, rejection.id)
        .await?
        .into_iter()
        .find(|line| line.debit > 0)
    else {
        return Ok(false);
    };
    let (account, what) = if review.action == "settle" {
        (
            settled_account(pool, review).await?,
            "Rejected Register expense settled",
        )
    } else {
        (
            ensure_register_account(pool, b, b, &review.currency, "losses", 0, "").await?,
            "Rejected Register expense written off",
        )
    };
    let amount = to_recover.debit;
    post(
        pool,
        review,
        what,
        &[
            debit(account, amount),
            credit(to_recover.account_id, amount),
        ],
    )
    .await
}

async fn already_posted(pool: &MySqlPool, review: &Review) -> Result<bool, String> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM finance_journal_entries \
         WHERE business_id = ? AND source_type = ? AND source_id = ?",
    )
    .bind(review.business_id)
    .bind(SOURCE)
    .bind(review.id)
    .fetch_optional(pool)
    .await
    .map(|found| found.is_some())
    .map_err(|error| error.to_string())
}

async fn post_rejection_once(pool: &MySqlPool, review: &Review) -> Result<bool, String> {
    if already_posted(pool, review).await? {
        return Ok(false);
    }
    post_rejection(pool, review).await
}

async fn post_fact(pool: &MySqlPool, event: &Event) -> Result<bool, String> {
    if event.subject_type != "finance_expense" || event.business_id <= 0 || event.subject_id <= 0 {
        return Err(format!(
            "expense review fact {} has an unexpected subject \"{}\" {}",
            event.id, event.subject_type, event.subject_id
        ));
    }
    let fact: ReviewedExpense = serde_json::from_str(&event.payload)
        .map_err(|error| format!("expense review fact {}: {error}", event.id))?;
    match fact.action.as_str() {
        // Facts from before a review could move money name no action.
        "" | "confirm" | "correct" => return Ok(false),
        "reject" | "settle" | "write_off" => {}
        other => {
            return Err(format!(
                "expense review fact {} has an unknown action \"{other}\"",
                event.id
            ))
        }
    }
    let review = review(pool, event.business_id, fact.review_event_id).await?;
    if review.expense_id != event.subject_id || review.action != fact.action {
        return Err(format!(
            "expense review fact {} does not match review {}",
            event.id, review.id
        ));
    }
    if review.action == "reject" {
        return post_rejection_once(pool, &review).await;
    }
    if already_posted(pool, &review).await? {
        return Ok(false);
    }
    post_ending(pool, &review).await
}

pub struct ExpenseReviewSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl ExpenseReviewSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for ExpenseReviewSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != FACT_TYPE {
            return Ok(());
        }
        if post_fact(&self.pool, event).await? {
            self.backplane
                .invalidate(&[
                    format!("cache:journal:{}:*", event.business_id),
                    format!("cache:accounts:{}:*", event.business_id),
                ])
                .await;
        }
        Ok(())
    }
}

/// Posts reviews dispatched since the given time that a worker without this
/// subscriber acknowledged without posting.
pub async fn replay_held_expense_reviews(pool: &MySqlPool, since: NaiveDateTime) -> ReplayOutcome {
    replay_dispatched(pool, FACT_TYPE, since, |event| async move {
        post_fact(pool, &event).await
    })
    .await
}
