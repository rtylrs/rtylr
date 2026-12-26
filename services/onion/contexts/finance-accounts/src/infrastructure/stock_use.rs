//! What waste, staff meals and stock used in service cost, moved out of
//! purchases once per till entry. Purchases already carry the cost, so the
//! credit goes to a contra account and total expenses stay the same. Entries
//! recorded while the Register was off have no fact: there is no backfill.

use super::register::{
    ensure_expense_account, parse_thousandths, post_journal_entry, JournalEntry, JournalLine,
    ReplayOutcome,
};
use chrono::NaiveDateTime;
use onion_platform::eventbus::{self, Event, EventSubscriber};
use sqlx::MySqlPool;
use std::collections::BTreeSet;
use std::sync::Arc;

pub const FACT_TYPE: &str = "pos_stock_use_recorded";
const SOURCE: &str = "pos_stock_use";
const REPLAY_PAGE_SIZE: i64 = 200;

type Account = (&'static str, &'static str);
const WASTE: Account = ("6300", "Waste");
const STAFF_MEALS: Account = ("6310", "Staff meals");
const USED_IN_SERVICE: Account = ("6320", "Used in service");
/// The credit side of every stock use.
const MOVED_FROM_PURCHASES: Account = ("6390", "Stock used, moved from purchases");

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct RecordedUse {
    use_kind: String,
    location_name: String,
    product_name: String,
    quantity: String,
    cost: String,
    currency: String,
    occurred_on: String,
}

struct UseFact {
    business_id: i64,
    use_id: i64,
    used: RecordedUse,
}

fn fact_from_event(event: &Event) -> Result<UseFact, String> {
    if event.subject_type != SOURCE || event.business_id <= 0 || event.subject_id <= 0 {
        return Err(format!(
            "stock use fact {} has an unexpected subject \"{}\" {}",
            event.id, event.subject_type, event.subject_id
        ));
    }
    let used = serde_json::from_str(&event.payload).map_err(|error| {
        format!(
            "stock use {} of business {}: {error}",
            event.subject_id, event.business_id
        )
    })?;
    Ok(UseFact {
        business_id: event.business_id,
        use_id: event.subject_id,
        used,
    })
}

fn describe(name: &str, used: &RecordedUse) -> String {
    let mut text = name.to_string();
    let location = used.location_name.trim();
    if !location.is_empty() {
        text.push_str(" at ");
        text.push_str(location);
    }
    let what = [used.quantity.trim(), used.product_name.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if !what.is_empty() {
        text.push_str(": ");
        text.push_str(&what);
    }
    text
}

enum Outcome {
    Posted,
    /// Already in the journal, or nothing to post.
    Nothing,
    /// The business uses one of the account codes for something else.
    CodeTaken(String),
}

/// Finds an account code the business already uses for something else: the
/// cost of stock must not land in its rent. An account these postings already
/// use stays theirs, whatever the owner calls it now.
async fn taken_code(
    pool: &MySqlPool,
    business_id: i64,
    accounts: [Account; 2],
) -> Result<Option<String>, String> {
    for (code, name) in accounts {
        let taken = sqlx::query_scalar::<_, String>(
            "SELECT a.name FROM finance_accounts a \
             WHERE a.business_id = ? AND a.code = ? AND (a.name <> ? OR a.type <> 'expense') \
               AND NOT EXISTS (SELECT 1 FROM finance_journal_lines l \
                 JOIN finance_journal_entries e ON e.id = l.entry_id \
                 WHERE l.account_id = a.id AND e.business_id = a.business_id AND e.source_type = ?) \
             ORDER BY a.id LIMIT 1",
        )
        .bind(business_id)
        .bind(code)
        .bind(name)
        .bind(SOURCE)
        .fetch_optional(pool)
        .await
        .map_err(|error| error.to_string())?;
        if let Some(other) = taken {
            return Ok(Some(format!(
                "business {business_id} already uses account {code} for \"{other}\", so \"{name}\" cannot be posted there"
            )));
        }
    }
    Ok(None)
}

/// Whether the entry is in the journal, wherever the owner moved its accounts since.
async fn is_posted(pool: &MySqlPool, fact: &UseFact) -> Result<bool, String> {
    sqlx::query_scalar::<_, i64>(
        "SELECT CAST(EXISTS(SELECT 1 FROM finance_journal_entries \
         WHERE business_id = ? AND source_type = ? AND source_id = ?) AS SIGNED)",
    )
    .bind(fact.business_id)
    .bind(SOURCE)
    .bind(fact.use_id)
    .fetch_one(pool)
    .await
    .map(|found| found == 1)
    .map_err(|error| error.to_string())
}

async fn post_fact(pool: &MySqlPool, fact: &UseFact) -> Result<Outcome, String> {
    let (b, used) = (fact.business_id, &fact.used);
    let account = match used.use_kind.as_str() {
        "waste" => WASTE,
        "staff_meal" => STAFF_MEALS,
        "used_in_service" => USED_IN_SERVICE,
        other => {
            return Err(format!(
                "stock use {} of business {b} has an unknown kind \"{other}\"",
                fact.use_id
            ))
        }
    };
    let amount = parse_thousandths(&used.cost)
        .map_err(|error| format!("stock use {} of business {b}: {error}", fact.use_id))?;
    if amount == 0 || is_posted(pool, fact).await? {
        return Ok(Outcome::Nothing);
    }
    if let Some(reason) = taken_code(pool, b, [account, MOVED_FROM_PURCHASES]).await? {
        return Ok(Outcome::CodeTaken(reason));
    }
    let mut ids = [0i64; 2];
    for (id, (code, name)) in ids.iter_mut().zip([account, MOVED_FROM_PURCHASES]) {
        *id = ensure_expense_account(pool, b, code, name, &used.currency).await?;
    }
    let description = describe(account.1, used);
    let posted = post_journal_entry(
        pool,
        &JournalEntry {
            business_id: b,
            source_type: SOURCE,
            source_id: fact.use_id,
            day: &used.occurred_on,
            description: &description,
        },
        &[
            JournalLine {
                account_id: ids[0],
                debit: amount,
                credit: 0,
            },
            JournalLine {
                account_id: ids[1],
                debit: 0,
                credit: amount,
            },
        ],
    )
    .await?;
    Ok(if posted {
        Outcome::Posted
    } else {
        Outcome::Nothing
    })
}

pub struct StockUseSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl StockUseSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for StockUseSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != FACT_TYPE {
            return Ok(());
        }
        let fact = fact_from_event(event)?;
        match post_fact(&self.pool, &fact).await? {
            Outcome::Posted => {
                self.backplane
                    .invalidate(&[
                        format!("cache:journal:{}:*", event.business_id),
                        format!("cache:accounts:{}:*", event.business_id),
                    ])
                    .await
            }
            Outcome::Nothing => {}
            // Only the owner can free the code. An unacknowledged event would
            // hold up every other business's, so the replay job reports the
            // code on each run and posts this one once it is free.
            Outcome::CodeTaken(_) => {}
        }
        Ok(())
    }
}

/// Posts stock use facts dispatched since the given time that a worker
/// without this subscriber acknowledged without posting, or that wait for an
/// account code. A taken code is reported once, however many facts wait for it.
pub async fn replay_held_stock_use_facts(pool: &MySqlPool, since: NaiveDateTime) -> ReplayOutcome {
    let mut outcome = ReplayOutcome::default();
    let mut taken = BTreeSet::new();
    let mut after = 0u64;
    loop {
        let page = match eventbus::list_dispatched(pool, FACT_TYPE, since, after, REPLAY_PAGE_SIZE)
            .await
        {
            Ok(page) => page,
            Err(error) => {
                outcome
                    .errors
                    .push(format!("list dispatched stock use facts: {error}"));
                outcome.errors.extend(taken);
                return outcome;
            }
        };
        for item in &page {
            let event = &item.event;
            after = event.id;
            if outcome
                .result
                .latest
                .is_none_or(|latest| item.dispatched_at > latest)
            {
                outcome.result.latest = Some(item.dispatched_at);
            }
            let posted = match fact_from_event(event) {
                Ok(fact) => post_fact(pool, &fact).await,
                Err(error) => Err(error),
            };
            match posted {
                Ok(Outcome::Posted) => {
                    outcome.result.posted += 1;
                    outcome.result.businesses.insert(event.business_id);
                }
                Ok(Outcome::Nothing) => {}
                Ok(Outcome::CodeTaken(reason)) => {
                    outcome.result.failed += 1;
                    taken.insert(reason);
                }
                Err(error) => {
                    outcome.result.failed += 1;
                    outcome.errors.push(format!(
                        "stock use fact {} of business {}: {error}",
                        event.id, event.business_id
                    ));
                }
            }
        }
        if page.len() < REPLAY_PAGE_SIZE as usize {
            outcome.errors.extend(taken);
            return outcome;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn description_names_the_use_the_place_and_the_product() {
        let used = |payload: &str| serde_json::from_str::<RecordedUse>(payload).unwrap();
        assert_eq!(
            describe(
                STAFF_MEALS.1,
                &used(r#"{"location_name":" Hamra ","product_name":"Milk","quantity":"3 l"}"#)
            ),
            "Staff meals at Hamra: 3 l Milk"
        );
        assert_eq!(describe(WASTE.1, &used("{}")), "Waste");
    }

    #[test]
    fn a_fact_about_another_subject_is_refused() {
        let event = Event {
            id: 1,
            business_id: 1,
            event_type: FACT_TYPE.into(),
            subject_type: "pos_register_entry".into(),
            subject_id: 9,
            occurred_at: NaiveDateTime::default(),
            payload: "{}".into(),
            dedupe_key: String::new(),
        };
        assert!(fact_from_event(&event).is_err());
    }
}
