//! Money a customer leaves with the business (deposits, credit left over from
//! a tab payment, credit spent, given or reversed) posted from the store
//! credit ledger, once per ledger row. Rows written before their fact existed
//! are never posted: there is no backfill.

use super::register::{
    ensure_ledger_accounts, ensure_register_account, parse_thousandths, post_journal_entry,
    JournalEntry, JournalLine, ReplayOutcome,
};
use chrono::NaiveDateTime;
use onion_platform::eventbus::{self, Event, EventSubscriber};
use sqlx::MySqlPool;
use std::sync::Arc;

pub const FACT_TYPE: &str = "pos_store_credit_recorded";
const SOURCE: &str = "pos_store_credit";
const REPLAY_PAGE_SIZE: i64 = 200;
/// A reversal posts the row it reverses first; this bounds that chain.
const MAX_REVERSAL_DEPTH: u8 = 3;

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct RecordedCredit {
    #[serde(rename = "type")]
    kind: String,
    location_id: i64,
    location_name: String,
    amount: String,
    currency: String,
    method: String,
    order_id: i64,
    reverses_id: i64,
    occurred_on: String,
    note: String,
}

struct CreditFact {
    business_id: i64,
    transaction_id: i64,
    credit: RecordedCredit,
}

fn decode(business_id: i64, transaction_id: i64, payload: &str) -> Result<CreditFact, String> {
    let credit = serde_json::from_str(payload).map_err(|error| {
        format!("store credit {transaction_id} of business {business_id}: {error}")
    })?;
    Ok(CreditFact {
        business_id,
        transaction_id,
        credit,
    })
}

fn describe(fact: &CreditFact) -> String {
    let credit = &fact.credit;
    let mut text = match credit.kind.as_str() {
        "deposit" => "Customer deposit".to_string(),
        "redeem" => format!("Customer credit spent on order {}", credit.order_id),
        "issue" => "Customer credit issued".to_string(),
        "refund_credit" => "Customer credit from a refund".to_string(),
        "reversal" => format!("Reversal of customer credit {}", credit.reverses_id),
        other => format!("Customer credit {other}"),
    };
    let location = credit.location_name.trim();
    if !location.is_empty() {
        text.push_str(" at ");
        text.push_str(location);
    }
    let note = credit.note.trim();
    if !note.is_empty() {
        text.push_str(": ");
        text.push_str(note);
    }
    text
}

/// Where the customer's money went: the till's drawer for cash taken at a
/// location, Cash without one, Bank for card, Whish and OMT.
async fn money_account(pool: &MySqlPool, fact: &CreditFact) -> Result<i64, String> {
    let b = fact.business_id;
    let credit = &fact.credit;
    match credit.method.as_str() {
        "cash" if credit.location_id > 0 => {
            ensure_register_account(
                pool,
                b,
                b,
                &credit.currency,
                "drawer",
                credit.location_id,
                &credit.location_name,
            )
            .await
        }
        "cash" => Ok(ensure_ledger_accounts(pool, b, b, &credit.currency).await?[0]),
        "card" | "whish" | "omt" => {
            Ok(ensure_ledger_accounts(pool, b, b, &credit.currency).await?[1])
        }
        other => Err(format!(
            "store credit {} of business {b} names no known payment method \"{other}\"",
            fact.transaction_id
        )),
    }
}

async fn customer_credit_account(pool: &MySqlPool, fact: &CreditFact) -> Result<i64, String> {
    let b = fact.business_id;
    ensure_register_account(pool, b, b, &fact.credit.currency, "customer_credit", 0, "").await
}

async fn sales_account(pool: &MySqlPool, fact: &CreditFact) -> Result<i64, String> {
    let b = fact.business_id;
    Ok(ensure_ledger_accounts(pool, b, b, &fact.credit.currency).await?[2])
}

/// The lines a store credit row posted, or none when it posted nothing. An
/// entry Finance took out of the journal (voided, say) is an error, so the
/// reversal waits and shows up instead of being skipped.
async fn posted_lines(
    pool: &MySqlPool,
    business_id: i64,
    transaction_id: i64,
) -> Result<Vec<JournalLine>, String> {
    let status = sqlx::query_scalar::<_, String>(
        "SELECT status FROM finance_journal_entries \
         WHERE business_id = ? AND source_type = ? AND source_id = ?",
    )
    .bind(business_id)
    .bind(SOURCE)
    .bind(transaction_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    match status.as_deref() {
        None => return Ok(Vec::new()),
        Some("posted") => {}
        Some(other) => {
            return Err(format!(
                "store credit {transaction_id} of business {business_id} is {other} in the journal, so its reversal cannot mirror it"
            ))
        }
    }
    let rows = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT l.account_id, CAST(l.debit AS CHAR), CAST(l.credit AS CHAR) \
         FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id = e.id \
         WHERE e.business_id = ? AND e.source_type = ? AND e.source_id = ? AND e.status = 'posted' \
         ORDER BY l.id",
    )
    .bind(business_id)
    .bind(SOURCE)
    .bind(transaction_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    rows.into_iter()
        .map(|(account_id, debit, credit)| {
            Ok(JournalLine {
                account_id,
                debit: parse_thousandths(&debit)?,
                credit: parse_thousandths(&credit)?,
            })
        })
        .collect()
}

async fn already_posted(pool: &MySqlPool, fact: &CreditFact) -> Result<bool, String> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM finance_journal_entries \
         WHERE business_id = ? AND source_type = ? AND source_id = ?",
    )
    .bind(fact.business_id)
    .bind(SOURCE)
    .bind(fact.transaction_id)
    .fetch_optional(pool)
    .await
    .map(|found| found.is_some())
    .map_err(|error| error.to_string())
}

/// The fact the till recorded for a store credit row, if it recorded one.
async fn recorded_fact(
    pool: &MySqlPool,
    business_id: i64,
    transaction_id: i64,
) -> Result<Option<CreditFact>, String> {
    let payload = sqlx::query_scalar::<_, String>(
        "SELECT CAST(payload AS CHAR) FROM platform_events \
         WHERE business_id = ? AND event_type = ? AND subject_type = ? AND subject_id = ? \
         ORDER BY id LIMIT 1",
    )
    .bind(business_id)
    .bind(FACT_TYPE)
    .bind(SOURCE)
    .bind(transaction_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?;
    payload
        .map(|payload| decode(business_id, transaction_id, &payload))
        .transpose()
}

fn entry<'a>(fact: &'a CreditFact, description: &'a str) -> JournalEntry<'a> {
    JournalEntry {
        business_id: fact.business_id,
        source_type: SOURCE,
        source_id: fact.transaction_id,
        day: &fact.credit.occurred_on,
        description,
    }
}

/// A reversal undoes exactly what its original posted, read back from the
/// journal. An original that was never recorded as a fact (taken before this
/// release, or while posting was off) posted nothing, so neither does this.
async fn post_reversal(pool: &MySqlPool, fact: &CreditFact, depth: u8) -> Result<bool, String> {
    let (b, original_id) = (fact.business_id, fact.credit.reverses_id);
    if original_id <= 0 {
        return Err(format!(
            "store credit reversal {} of business {b} names no original",
            fact.transaction_id
        ));
    }
    let Some(original) = recorded_fact(pool, b, original_id).await? else {
        return Ok(false);
    };
    if parse_thousandths(&original.credit.amount)? != parse_thousandths(&fact.credit.amount)? {
        return Err(format!(
            "store credit reversal {} of business {b} does not match the amount of {original_id}",
            fact.transaction_id
        ));
    }
    if depth >= MAX_REVERSAL_DEPTH {
        return Err(format!(
            "store credit reversal {} of business {b} reverses too many reversals",
            fact.transaction_id
        ));
    }
    Box::pin(post_fact(pool, &original, depth + 1)).await?;
    let mut mirrored: Vec<JournalLine> = posted_lines(pool, b, original_id)
        .await?
        .into_iter()
        .map(|line| JournalLine {
            account_id: line.account_id,
            debit: line.credit,
            credit: line.debit,
        })
        .collect();
    mirrored.sort_by_key(|line| line.debit == 0);
    if mirrored.is_empty() {
        return Ok(false);
    }
    let description = describe(fact);
    post_journal_entry(pool, &entry(fact, &description), &mirrored).await
}

async fn post_fact(pool: &MySqlPool, fact: &CreditFact, depth: u8) -> Result<bool, String> {
    if fact.business_id <= 0 || fact.transaction_id <= 0 {
        return Err(format!(
            "store credit {} of business {} cannot be posted",
            fact.transaction_id, fact.business_id
        ));
    }
    if already_posted(pool, fact).await? {
        return Ok(false);
    }
    let credit = &fact.credit;
    let (debit, credited) = match credit.kind.as_str() {
        "deposit" => (
            money_account(pool, fact).await?,
            customer_credit_account(pool, fact).await?,
        ),
        "issue" | "refund_credit" => (
            sales_account(pool, fact).await?,
            customer_credit_account(pool, fact).await?,
        ),
        // Till order sales do not post 4000 yet. Once they do, the credit
        // tender must debit 2300 there and this arm must post nothing; and a
        // redeem must never carry the order_id of an order put on account
        // (invoiced). Either would count the revenue twice.
        "redeem" if credit.order_id > 0 => (
            customer_credit_account(pool, fact).await?,
            sales_account(pool, fact).await?,
        ),
        // Credit spent on an invoice lowers 2300 through that invoice's
        // Finance payment. An adjustment names no account to post against.
        "redeem" | "adjust" => return Ok(false),
        "reversal" => return post_reversal(pool, fact, depth).await,
        other => {
            return Err(format!(
                "store credit {} of business {} has an unknown type \"{other}\"",
                fact.transaction_id, fact.business_id
            ))
        }
    };
    let amount = parse_thousandths(&credit.amount).map_err(|error| {
        format!(
            "store credit {} of business {}: {error}",
            fact.transaction_id, fact.business_id
        )
    })?;
    if amount == 0 {
        return Ok(false);
    }
    let description = describe(fact);
    post_journal_entry(
        pool,
        &entry(fact, &description),
        &[
            JournalLine {
                account_id: debit,
                debit: amount,
                credit: 0,
            },
            JournalLine {
                account_id: credited,
                debit: 0,
                credit: amount,
            },
        ],
    )
    .await
}

fn fact_from_event(event: &Event) -> Result<CreditFact, String> {
    if event.subject_type != SOURCE || event.business_id <= 0 || event.subject_id <= 0 {
        return Err(format!(
            "store credit fact {} has an unexpected subject \"{}\" {}",
            event.id, event.subject_type, event.subject_id
        ));
    }
    decode(event.business_id, event.subject_id, &event.payload)
}

pub struct CustomerMoneySubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl CustomerMoneySubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for CustomerMoneySubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != FACT_TYPE {
            return Ok(());
        }
        let fact = fact_from_event(event)?;
        if post_fact(&self.pool, &fact, 0).await? {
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

/// Posts store credit facts dispatched since the given time that a worker
/// without this subscriber acknowledged without posting.
pub async fn replay_held_customer_money_facts(
    pool: &MySqlPool,
    since: NaiveDateTime,
) -> ReplayOutcome {
    let mut outcome = ReplayOutcome::default();
    let mut after = 0u64;
    loop {
        let page = match eventbus::list_dispatched(pool, FACT_TYPE, since, after, REPLAY_PAGE_SIZE)
            .await
        {
            Ok(page) => page,
            Err(error) => {
                outcome
                    .errors
                    .push(format!("list dispatched store credit facts: {error}"));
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
                Ok(fact) => post_fact(pool, &fact, 0).await,
                Err(error) => Err(error),
            };
            match posted {
                Ok(true) => {
                    outcome.result.posted += 1;
                    outcome.result.businesses.insert(event.business_id);
                }
                Ok(false) => {}
                Err(error) => {
                    outcome.result.failed += 1;
                    outcome.errors.push(format!(
                        "store credit fact {} of business {}: {error}",
                        event.id, event.business_id
                    ));
                }
            }
        }
        if page.len() < REPLAY_PAGE_SIZE as usize {
            return outcome;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(payload: &str) -> CreditFact {
        decode(1, 9, payload).unwrap()
    }

    #[test]
    fn description_names_the_move_the_location_and_the_note() {
        let deposit = fact(
            r#"{"type":"deposit","location_name":" Hamra ","note":"Left over from a tab payment"}"#,
        );
        assert_eq!(
            describe(&deposit),
            "Customer deposit at Hamra: Left over from a tab payment"
        );
        assert_eq!(
            describe(&fact(r#"{"type":"redeem","order_id":77}"#)),
            "Customer credit spent on order 77"
        );
        assert_eq!(
            describe(&fact(r#"{"type":"reversal","reverses_id":5}"#)),
            "Reversal of customer credit 5"
        );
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
