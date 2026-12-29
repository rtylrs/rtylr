//! POS Register entries posted as balanced journal entries, plus replay of
//! facts an older release acknowledged without posting.

use super::register_void::{post_register_void, VOID};
use chrono::NaiveDateTime;
use onion_platform::eventbus::{self, Event, EventSubscriber};
use sha2::{Digest, Sha256};
use sqlx::mysql::MySqlConnection;
use sqlx::{MySql, MySqlPool, QueryBuilder};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

pub(super) const SOURCE_REGISTER_ENTRY: &str = "pos_register_entry";
const REPLAY_PAGE_SIZE: i64 = 200;

#[derive(serde::Deserialize, Default)]
struct RecordedRegisterEntry {
    #[serde(default)]
    location_id: i64,
    #[serde(default)]
    location_name: String,
    #[serde(default, rename = "type")]
    entry_type: String,
    #[serde(default, rename = "from")]
    from_place: String,
    #[serde(default, rename = "to")]
    to_place: String,
    #[serde(default)]
    amount: String,
    #[serde(default)]
    currency: String,
    #[serde(default)]
    occurred_on: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    voids_id: i64,
}

#[derive(Debug, Clone, Default)]
pub struct RegisterPosting {
    pub entry_id: i64,
    pub business_id: i64,
    pub location_id: i64,
    pub location_name: String,
    pub entry_type: String,
    pub from_place: String,
    pub to_place: String,
    pub amount: String,
    pub currency: String,
    pub occurred_on: String,
    pub description: String,
    /// The entry a void undoes; 0 on every other type.
    pub voids_id: i64,
}

fn money_from_customer(posting: &RegisterPosting) -> bool {
    matches!(
        posting.entry_type.as_str(),
        "customer_payment" | "customer_deposit"
    )
}

pub(super) fn parse_thousandths(value: &str) -> Result<i64, String> {
    let s = value.trim();
    if s.is_empty() || s.starts_with('-') || s.starts_with('+') {
        return Err(format!(
            "amount {value:?} is not a decimal with at most three places"
        ));
    }
    let (whole, fraction) = match s.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (s, None),
    };
    if whole.is_empty() || !whole.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "amount {value:?} is not a decimal with at most three places"
        ));
    }
    let fraction = match fraction {
        Some(fraction) => {
            if fraction.is_empty()
                || fraction.len() > 3
                || !fraction.bytes().all(|byte| byte.is_ascii_digit())
            {
                return Err(format!(
                    "amount {value:?} is not a decimal with at most three places"
                ));
            }
            fraction
        }
        None => "",
    };
    let units: i64 = whole
        .parse()
        .map_err(|error| format!("amount {value:?}: {error}"))?;
    let mut parts: i64 = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse()
            .map_err(|error| format!("amount {value:?}: {error}"))?
    };
    for _ in fraction.len()..3 {
        parts *= 10;
    }
    if units > i64::MAX / 1000 || units * 1000 > i64::MAX - parts {
        return Err(format!("amount {value:?} is too large"));
    }
    Ok(units * 1000 + parts)
}

fn format_thousandths(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let value = amount.unsigned_abs();
    format!("{sign}{}.{:03}", value / 1000, value % 1000)
}

fn account_name(prefix: &str, location: &str) -> String {
    let room = 255usize.saturating_sub(prefix.chars().count());
    let mut chars = location.chars();
    let clipped: String = chars.by_ref().take(room).collect();
    let location = if chars.next().is_some() {
        clipped.trim_end().to_string()
    } else {
        location.to_string()
    };
    format!("{prefix}{location}")
}

fn register_account_spec(
    kind: &str,
    location_id: i64,
    location_name: &str,
) -> Result<(String, String, String), String> {
    match kind {
        "drawer" | "safe" => {
            if location_id <= 0 {
                return Err(format!("a {kind} account needs its location"));
            }
            let mut location = location_name.trim().to_string();
            if location.is_empty() {
                location = format!("location {location_id}");
            }
            if kind == "drawer" {
                Ok((
                    format!("1050-{location_id}"),
                    account_name("Register drawer: ", &location),
                    "asset".to_string(),
                ))
            } else {
                Ok((
                    format!("1060-{location_id}"),
                    account_name("Safe: ", &location),
                    "asset".to_string(),
                ))
            }
        }
        "exchange" => Ok((
            "1090".to_string(),
            "Currency exchange clearing".to_string(),
            "asset".to_string(),
        )),
        "cash_in_to_classify" => Ok((
            "2900".to_string(),
            "Register cash in, to classify".to_string(),
            "liability".to_string(),
        )),
        "customer_credit" => Ok((
            "2300".to_string(),
            "Customer deposits and credit".to_string(),
            "liability".to_string(),
        )),
        "to_recover" => Ok((
            "1210".to_string(),
            "Register amounts to recover".to_string(),
            "asset".to_string(),
        )),
        "losses" => Ok((
            "6900".to_string(),
            "Register losses written off".to_string(),
            "expense".to_string(),
        )),
        "payable" => Ok((
            "2000".to_string(),
            "Accounts payable".to_string(),
            "liability".to_string(),
        )),
        other => Err(format!("unknown Register account \"{other}\"")),
    }
}

async fn ensure_account_locked(
    conn: &mut MySqlConnection,
    owner_id: i64,
    business_id: i64,
    code: &str,
    name: &str,
    account_type: &str,
    currency: &str,
) -> sqlx::Result<(i64, bool)> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM finance_accounts \
         WHERE business_id = ? AND code = ? AND type = ? \
           AND COALESCE(NULLIF(currency, ''), 'USD') = ? \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(business_id)
    .bind(code)
    .bind(account_type)
    .bind(currency)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = found {
        return Ok((id, false));
    }
    let result = sqlx::query(
        "INSERT INTO finance_accounts \
           (owner_id, business_id, name, code, type, currency, balance, is_active) \
         VALUES (?, ?, ?, ?, ?, ?, 0, 1)",
    )
    .bind(owner_id)
    .bind(business_id)
    .bind(name)
    .bind(code)
    .bind(account_type)
    .bind(currency)
    .execute(&mut *conn)
    .await?;
    let id = i64::try_from(result.last_insert_id())
        .map_err(|error| sqlx::Error::Decode(Box::new(error)))?;
    Ok((id, true))
}

async fn ensure_account(
    conn: &mut MySqlConnection,
    owner_id: i64,
    business_id: i64,
    code: &str,
    name: &str,
    account_type: &str,
    currency: &str,
) -> sqlx::Result<(i64, bool)> {
    let currency = if currency.is_empty() { "USD" } else { currency };
    let hash = Sha256::digest(format!("{business_id}\0{code}\0{account_type}\0{currency}"));
    let lock = format!("finance_account:{:.32}", format!("{hash:x}"));
    let acquired: Option<i64> = sqlx::query_scalar("SELECT GET_LOCK(?, 10)")
        .bind(&lock)
        .fetch_one(&mut *conn)
        .await?;
    if acquired != Some(1) {
        return Err(sqlx::Error::Protocol(format!(
            "timed out waiting to create ledger account {code} of business {business_id}"
        )));
    }
    let result = ensure_account_locked(
        &mut *conn,
        owner_id,
        business_id,
        code,
        name,
        account_type,
        currency,
    )
    .await;
    let _ = sqlx::query("SELECT RELEASE_LOCK(?)")
        .bind(&lock)
        .execute(&mut *conn)
        .await;
    result
}

pub(super) async fn ensure_register_account(
    pool: &MySqlPool,
    owner_id: i64,
    business_id: i64,
    currency: &str,
    kind: &str,
    location_id: i64,
    location_name: &str,
) -> Result<i64, String> {
    let (code, name, account_type) = register_account_spec(kind, location_id, location_name)?;
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    conn.close_on_drop();
    let (id, _) = ensure_account(
        &mut conn,
        owner_id,
        business_id,
        &code,
        &name,
        &account_type,
        currency,
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok(id)
}

pub(super) async fn ensure_expense_account(
    pool: &MySqlPool,
    business_id: i64,
    code: &str,
    name: &str,
    currency: &str,
) -> Result<i64, String> {
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    conn.close_on_drop();
    ensure_account(
        &mut conn,
        business_id,
        business_id,
        code,
        name,
        "expense",
        currency,
    )
    .await
    .map(|(id, _)| id)
    .map_err(|error| error.to_string())
}

/// Cash 1000, Bank 1010, Sales 4000 and Operating expenses 6000, in this order.
pub(super) async fn ensure_ledger_accounts(
    pool: &MySqlPool,
    owner_id: i64,
    business_id: i64,
    currency: &str,
) -> Result<[i64; 4], String> {
    let mut conn = pool.acquire().await.map_err(|error| error.to_string())?;
    conn.close_on_drop();
    let mut ids = [0i64; 4];
    for (slot, (code, name, account_type)) in ids.iter_mut().zip([
        ("1000", "Cash", "asset"),
        ("1010", "Bank", "asset"),
        ("4000", "Sales", "revenue"),
        ("6000", "Operating expenses", "expense"),
    ]) {
        let (id, _) = ensure_account(
            &mut conn,
            owner_id,
            business_id,
            code,
            name,
            account_type,
            currency,
        )
        .await
        .map_err(|error| error.to_string())?;
        *slot = id;
    }
    Ok(ids)
}

async fn register_place_account(
    pool: &MySqlPool,
    posting: &RegisterPosting,
    place: &str,
    debit: bool,
) -> Result<i64, String> {
    match place {
        "drawer" => {
            ensure_register_account(
                pool,
                posting.business_id,
                posting.business_id,
                &posting.currency,
                "drawer",
                posting.location_id,
                &posting.location_name,
            )
            .await
        }
        "safe" => {
            ensure_register_account(
                pool,
                posting.business_id,
                posting.business_id,
                &posting.currency,
                "safe",
                posting.location_id,
                &posting.location_name,
            )
            .await
        }
        "exchange" | "payable" => {
            ensure_register_account(
                pool,
                posting.business_id,
                posting.business_id,
                &posting.currency,
                place,
                0,
                "",
            )
            .await
        }
        "outside" => {
            if !debit {
                ensure_register_account(
                    pool,
                    posting.business_id,
                    posting.business_id,
                    &posting.currency,
                    "cash_in_to_classify",
                    0,
                    "",
                )
                .await
            } else {
                let accounts = ensure_ledger_accounts(
                    pool,
                    posting.business_id,
                    posting.business_id,
                    &posting.currency,
                )
                .await?;
                Ok(accounts[3])
            }
        }
        other => Err(format!(
            "register entry {} names an unknown place \"{other}\"",
            posting.entry_id
        )),
    }
}

fn register_description(posting: &RegisterPosting) -> String {
    let label = match posting.entry_type.as_str() {
        "drop" => "drop to the safe",
        "cash_out" => "cash out",
        "expense" => "expense",
        "delivery_on_account" => "delivery on account",
        "swap_out" => "currency swap, out",
        "swap_in" => "currency swap, in",
        "cash_in" => {
            if posting.from_place == "safe" {
                "top-up from the safe"
            } else {
                "cash in"
            }
        }
        other => other,
    };
    let mut text = format!("Register {label}");
    let location = posting.location_name.trim();
    if !location.is_empty() {
        text.push_str(" at ");
        text.push_str(location);
    }
    let note = posting.description.trim();
    if !note.is_empty() {
        text.push_str(": ");
        text.push_str(note);
    }
    text
}

async fn require_three_places(pool: &MySqlPool) -> Result<(), String> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.columns \
         WHERE table_schema = DATABASE() AND table_name = 'finance_journal_lines' \
           AND column_name IN ('debit', 'credit') AND numeric_scale >= 3",
    )
    .fetch_one(pool)
    .await
    .map_err(|error| error.to_string())?;
    if count != 2 {
        return Err("journal keeps two decimal places; cannot post a third".to_string());
    }
    Ok(())
}

/// One journal line: the account and its debit and credit in thousandths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct JournalLine {
    pub account_id: i64,
    pub debit: i64,
    pub credit: i64,
}

pub(super) struct JournalEntry<'a> {
    pub business_id: i64,
    pub source_type: &'a str,
    pub source_id: i64,
    pub day: &'a str,
    pub description: &'a str,
}

/// Posts a balanced entry once per business and source. Returns false when
/// the source was already posted.
pub(super) async fn post_journal_entry(
    pool: &MySqlPool,
    entry: &JournalEntry<'_>,
    lines: &[JournalLine],
) -> Result<bool, String> {
    let total = |side: fn(&JournalLine) -> i64| {
        lines
            .iter()
            .try_fold(0i64, |sum, line| sum.checked_add(side(line)))
    };
    let debit = total(|line| line.debit);
    if lines.is_empty()
        || debit.is_none()
        || debit != total(|line| line.credit)
        || lines
            .iter()
            .any(|line| line.debit < 0 || line.credit < 0 || (line.debit > 0) == (line.credit > 0))
    {
        return Err(format!(
            "{} {} of business {} does not balance",
            entry.source_type, entry.source_id, entry.business_id
        ));
    }
    if lines
        .iter()
        .any(|line| line.debit % 10 != 0 || line.credit % 10 != 0)
    {
        require_three_places(pool).await?;
    }
    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let result = sqlx::query(
        "INSERT INTO finance_journal_entries \
           (owner_id, business_id, date, description, status, source_type, source_id, posted_at) \
         VALUES (?, ?, ?, ?, 'posted', ?, ?, CURRENT_TIMESTAMP)",
    )
    .bind(entry.business_id)
    .bind(entry.business_id)
    .bind(entry.day)
    .bind(entry.description)
    .bind(entry.source_type)
    .bind(entry.source_id)
    .execute(&mut *tx)
    .await;
    let result = match result {
        Ok(result) => result,
        Err(error)
            if error
                .as_database_error()
                .is_some_and(|db| db.is_unique_violation()) =>
        {
            return Ok(false)
        }
        Err(error) => return Err(error.to_string()),
    };
    let entry_id = i64::try_from(result.last_insert_id()).map_err(|error| error.to_string())?;
    QueryBuilder::<MySql>::new(
        "INSERT INTO finance_journal_lines (entry_id, account_id, debit, credit) ",
    )
    .push_values(lines, |mut row, line| {
        row.push_bind(entry_id)
            .push_bind(line.account_id)
            .push_bind(format_thousandths(line.debit))
            .push_bind(format_thousandths(line.credit));
    })
    .build()
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(true)
}

/// The lines a source posted, or none when it posted nothing. An entry taken
/// out of the journal (voided, say) is an error, so what builds on it waits
/// and shows up instead of being skipped.
pub(super) async fn posted_lines(
    pool: &MySqlPool,
    business_id: i64,
    source_type: &str,
    source_id: i64,
) -> Result<Vec<JournalLine>, String> {
    let rows = sqlx::query_as::<_, (String, i64, String, String)>(
        "SELECT e.status, l.account_id, CAST(l.debit AS CHAR), CAST(l.credit AS CHAR) \
         FROM finance_journal_entries e JOIN finance_journal_lines l ON l.entry_id = e.id \
         WHERE e.business_id = ? AND e.source_type = ? AND e.source_id = ? ORDER BY l.id",
    )
    .bind(business_id)
    .bind(source_type)
    .bind(source_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;
    rows.into_iter()
        .map(|(status, account_id, debit, credit)| {
            if status != "posted" {
                return Err(format!(
                    "{source_type} {source_id} of business {business_id} is {status} in the journal, so nothing can be posted from it"
                ));
            }
            Ok(JournalLine {
                account_id,
                debit: parse_thousandths(&debit)?,
                credit: parse_thousandths(&credit)?,
            })
        })
        .collect()
}

async fn post_operational_entry(
    pool: &MySqlPool,
    posting: &RegisterPosting,
    amount: i64,
    debit_account_id: i64,
    credit_account_id: i64,
) -> Result<bool, String> {
    if amount <= 0 {
        return Ok(false);
    }
    let description = register_description(posting);
    post_journal_entry(
        pool,
        &JournalEntry {
            business_id: posting.business_id,
            source_type: SOURCE_REGISTER_ENTRY,
            source_id: posting.entry_id,
            day: &posting.occurred_on,
            description: &description,
        },
        &[
            JournalLine {
                account_id: debit_account_id,
                debit: amount,
                credit: 0,
            },
            JournalLine {
                account_id: credit_account_id,
                debit: 0,
                credit: amount,
            },
        ],
    )
    .await
}

/// Posts the cash a Register entry moved. Money from a customer is left to
/// the invoice payment Finance records. Idempotent per Register entry.
pub async fn post_register_entry(
    pool: &MySqlPool,
    posting: &RegisterPosting,
) -> Result<bool, String> {
    if posting.business_id <= 0 || posting.entry_id <= 0 {
        return Err(format!(
            "register entry {} of business {} cannot be posted",
            posting.entry_id, posting.business_id
        ));
    }
    if money_from_customer(posting) {
        return Ok(false);
    }
    if posting.entry_type == VOID {
        return post_register_void(pool, posting).await;
    }
    let amount = parse_thousandths(&posting.amount)
        .map_err(|error| format!("register entry {}: {error}", posting.entry_id))?;
    if amount <= 0 {
        return Err(format!(
            "register entry {}: amount {:?} is not positive",
            posting.entry_id, posting.amount
        ));
    }
    let debit = register_place_account(pool, posting, &posting.to_place, true).await?;
    let credit = register_place_account(pool, posting, &posting.from_place, false).await?;
    post_operational_entry(pool, posting, amount, debit, credit).await
}

fn register_posting_from_event(event: &Event) -> Result<RegisterPosting, String> {
    let entry: RecordedRegisterEntry = serde_json::from_str(&event.payload)
        .map_err(|error| format!("decode register entry fact {}: {error}", event.id))?;
    Ok(RegisterPosting {
        entry_id: event.subject_id,
        business_id: event.business_id,
        location_id: entry.location_id,
        location_name: entry.location_name,
        entry_type: entry.entry_type,
        from_place: entry.from_place,
        to_place: entry.to_place,
        amount: entry.amount,
        currency: entry.currency,
        occurred_on: entry.occurred_on,
        description: entry.description,
        voids_id: entry.voids_id,
    })
}

pub struct RegisterEntrySubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl RegisterEntrySubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for RegisterEntrySubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != "pos_register_entry_recorded" {
            return Ok(());
        }
        if event.subject_type != "pos_register_entry"
            || event.business_id <= 0
            || event.subject_id <= 0
        {
            return Err(format!(
                "register entry fact {} has an unexpected subject \"{}\" {}",
                event.id, event.subject_type, event.subject_id
            ));
        }
        let posting = register_posting_from_event(event)?;
        let posted = post_register_entry(&self.pool, &posting).await?;
        if posted {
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

#[derive(Debug, Default, Clone)]
pub struct ReplayResult {
    pub posted: usize,
    pub failed: usize,
    pub latest: Option<NaiveDateTime>,
    pub businesses: BTreeSet<i64>,
}

#[derive(Debug, Default)]
pub struct ReplayOutcome {
    pub result: ReplayResult,
    pub errors: Vec<String>,
}

async fn held_among(
    pool: &MySqlPool,
    facts: &[(Event, NaiveDateTime)],
) -> Result<HashMap<u64, bool>, String> {
    let mut by_business: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for (event, _) in facts {
        by_business
            .entry(event.business_id)
            .or_default()
            .push(event.subject_id);
    }
    let mut posted_by_business: HashMap<i64, HashMap<i64, bool>> = HashMap::new();
    for (business, entries) in by_business {
        let mut query = QueryBuilder::<MySql>::new(
            "SELECT source_id FROM finance_journal_entries \
             WHERE business_id = ",
        );
        query.push_bind(business);
        query
            .push(" AND source_type = ")
            .push_bind(SOURCE_REGISTER_ENTRY);
        query.push(" AND source_id IN (");
        let mut separated = query.separated(", ");
        for id in &entries {
            separated.push_bind(*id);
        }
        query.push(")");
        let rows = query
            .build_query_scalar::<i64>()
            .fetch_all(pool)
            .await
            .map_err(|error| {
                format!("read posted register entries of business {business}: {error}")
            })?;
        let mut posted = HashMap::new();
        for id in rows {
            posted.insert(id, true);
        }
        posted_by_business.insert(business, posted);
    }
    let mut held = HashMap::new();
    for (event, _) in facts {
        let posted = posted_by_business
            .get(&event.business_id)
            .is_some_and(|entries| entries.contains_key(&event.subject_id));
        if !posted {
            held.insert(event.id, true);
        }
    }
    Ok(held)
}

/// Hands every fact of a type dispatched since the given time to `post`, which
/// says whether it posted one that a worker without its subscriber had
/// acknowledged. `post` must be safe to repeat.
pub(super) async fn replay_dispatched<F, Fut>(
    pool: &MySqlPool,
    fact_type: &str,
    since: NaiveDateTime,
    post: F,
) -> ReplayOutcome
where
    F: Fn(Event) -> Fut,
    Fut: std::future::Future<Output = Result<bool, String>>,
{
    let mut outcome = ReplayOutcome::default();
    let mut after = 0u64;
    loop {
        let page = match eventbus::list_dispatched(pool, fact_type, since, after, REPLAY_PAGE_SIZE)
            .await
        {
            Ok(page) => page,
            Err(error) => {
                outcome
                    .errors
                    .push(format!("list dispatched {fact_type} facts: {error}"));
                return outcome;
            }
        };
        let last = page.len() < REPLAY_PAGE_SIZE as usize;
        for item in page {
            let (id, business) = (item.event.id, item.event.business_id);
            after = id;
            outcome.result.latest = outcome.result.latest.max(Some(item.dispatched_at));
            match post(item.event).await {
                Ok(true) => {
                    outcome.result.posted += 1;
                    outcome.result.businesses.insert(business);
                }
                Ok(false) => {}
                Err(error) => {
                    outcome.result.failed += 1;
                    outcome.errors.push(format!(
                        "{fact_type} fact {id} of business {business}: {error}"
                    ));
                }
            }
        }
        if last {
            return outcome;
        }
    }
}

/// Posts Register facts dispatched since the given time that have no journal
/// entry in their own business.
pub async fn replay_held_register_facts(pool: &MySqlPool, since: NaiveDateTime) -> ReplayOutcome {
    let mut outcome = ReplayOutcome::default();
    let mut after = 0u64;
    loop {
        let events = match eventbus::list_dispatched(
            pool,
            "pos_register_entry_recorded",
            since,
            after,
            REPLAY_PAGE_SIZE,
        )
        .await
        {
            Ok(events) => events,
            Err(error) => {
                outcome
                    .errors
                    .push(format!("list dispatched register facts: {error}"));
                return outcome;
            }
        };
        let facts: Vec<(Event, NaiveDateTime)> = events
            .into_iter()
            .filter(|item| {
                item.event.subject_type == "pos_register_entry"
                    && item.event.business_id > 0
                    && item.event.subject_id > 0
            })
            .map(|item| (item.event, item.dispatched_at))
            .collect();
        let held = match held_among(pool, &facts).await {
            Ok(held) => held,
            Err(error) => {
                outcome.errors.push(error);
                return outcome;
            }
        };
        for (event, dispatched_at) in &facts {
            after = event.id;
            if outcome
                .result
                .latest
                .is_none_or(|latest| *dispatched_at > latest)
            {
                outcome.result.latest = Some(*dispatched_at);
            }
            if !held.get(&event.id).copied().unwrap_or(false) {
                continue;
            }
            let posting = match register_posting_from_event(event) {
                Ok(posting) => posting,
                Err(error) => {
                    outcome.result.failed += 1;
                    outcome.errors.push(format!(
                        "register fact {} of business {}: {error}",
                        event.id, event.business_id
                    ));
                    continue;
                }
            };
            if money_from_customer(&posting) {
                continue;
            }
            match post_register_entry(pool, &posting).await {
                // An undo of an entry that never reached Finance posts nothing.
                Ok(false) => {}
                Ok(true) => {
                    outcome.result.posted += 1;
                    outcome.result.businesses.insert(event.business_id);
                }
                Err(error) => {
                    outcome.result.failed += 1;
                    outcome.errors.push(format!(
                        "register fact {} of business {}: {error}",
                        event.id, event.business_id
                    ));
                }
            }
        }
        if facts.len() < REPLAY_PAGE_SIZE as usize {
            return outcome;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousandths_parse_keeps_two_and_three_place_amounts() {
        assert_eq!(parse_thousandths("1.230").unwrap(), 1230);
        assert_eq!(parse_thousandths("1.235").unwrap(), 1235);
        assert_eq!(parse_thousandths("5").unwrap(), 5000);
        for bad in [
            "-5.000", "five", "1.23.4", "1.230abc", "1.2345", "1.23x", "",
        ] {
            assert!(parse_thousandths(bad).is_err(), "{bad} accepted");
        }
        assert_eq!(format_thousandths(1235), "1.235");
        assert_eq!(format_thousandths(1230), "1.230");
    }

    #[test]
    fn register_accounts_are_scoped_by_location_and_name_fits_column() {
        let long = "x".repeat(300);
        let (code, name, kind) = register_account_spec("drawer", 4, " Hamra ").unwrap();
        assert_eq!((code.as_str(), kind.as_str()), ("1050-4", "asset"));
        assert_eq!(name, "Register drawer: Hamra");
        let (_, name, _) = register_account_spec("safe", 9, "").unwrap();
        assert_eq!(name, "Safe: location 9");
        let (_, name, _) = register_account_spec("drawer", 3, &long).unwrap();
        assert_eq!(name.chars().count(), 255);
        assert_eq!(register_account_spec("exchange", 0, "").unwrap().0, "1090");
        assert_eq!(
            register_account_spec("customer_credit", 0, "").unwrap(),
            (
                "2300".to_string(),
                "Customer deposits and credit".to_string(),
                "liability".to_string()
            )
        );
        for (kind, code, account_type) in [
            ("to_recover", "1210", "asset"),
            ("losses", "6900", "expense"),
        ] {
            let spec = register_account_spec(kind, 0, "").unwrap();
            assert_eq!((spec.0.as_str(), spec.2.as_str()), (code, account_type));
        }
        assert_eq!(
            register_account_spec("payable", 0, "").unwrap(),
            (
                "2000".to_string(),
                "Accounts payable".to_string(),
                "liability".to_string()
            )
        );
        assert!(register_account_spec("drawer", 0, "").is_err());
        assert!(register_account_spec("bank", 0, "").is_err());
    }

    #[test]
    fn description_names_the_move_location_and_note() {
        let posting = RegisterPosting {
            entry_type: "cash_in".into(),
            from_place: "safe".into(),
            location_name: "Hamra".into(),
            description: "Change for the morning".into(),
            ..Default::default()
        };
        assert_eq!(
            register_description(&posting),
            "Register top-up from the safe at Hamra: Change for the morning"
        );
        let posting = RegisterPosting {
            entry_type: "cash_in".into(),
            ..Default::default()
        };
        assert_eq!(register_description(&posting), "Register cash in");
        let posting = RegisterPosting {
            entry_type: "delivery_on_account".into(),
            from_place: "payable".into(),
            location_name: "Hamra".into(),
            description: "Milk crates".into(),
            ..Default::default()
        };
        assert_eq!(
            register_description(&posting),
            "Register delivery on account at Hamra: Milk crates"
        );
    }
}

#[cfg(test)]
mod db_tests {
    use super::*;

    fn posting(business: i64, location: i64, entry: i64, amount: &str) -> RegisterPosting {
        RegisterPosting {
            entry_id: entry,
            business_id: business,
            location_id: location,
            location_name: format!("Cafe {location}"),
            entry_type: "drop".into(),
            from_place: "drawer".into(),
            to_place: "safe".into(),
            amount: amount.into(),
            currency: "USD".into(),
            occurred_on: "2026-12-15".into(),
            description: String::new(),
            voids_id: 0,
        }
    }

    async fn cleanup(pool: &MySqlPool, business_a: i64, business_b: i64) {
        for business in [business_a, business_b] {
            let _ = sqlx::query(
                "DELETE l FROM finance_journal_lines l \
                 JOIN finance_journal_entries e ON e.id = l.entry_id \
                 WHERE e.business_id = ?",
            )
            .bind(business)
            .execute(pool)
            .await;
            let _ = sqlx::query("DELETE FROM finance_journal_entries WHERE business_id = ?")
                .bind(business)
                .execute(pool)
                .await;
            let _ = sqlx::query("DELETE FROM finance_accounts WHERE business_id = ?")
                .bind(business)
                .execute(pool)
                .await;
        }
    }

    #[tokio::test]
    #[ignore = "isolated Finance schema"]
    async fn register_facts_post_once_per_entry_into_each_businesses_accounts() -> sqlx::Result<()>
    {
        let pool = MySqlPool::connect("mysql://root:fixture@127.0.0.1:33306/accounts").await?;
        let business_a = 994_700_001_i64;
        let business_b = 994_700_002_i64;
        cleanup(&pool, business_a, business_b).await;
        for posting in [
            posting(business_a, 41, 501, "40.250"),
            posting(business_a, 41, 501, "40.250"),
            posting(business_b, 42, 501, "7.000"),
        ] {
            post_register_entry(&pool, &posting)
                .await
                .map_err(sqlx::Error::Protocol)?;
        }
        let lines = sqlx::query_as::<_, (String, String, String)>(
            "SELECT a.code, CAST(l.debit AS CHAR), CAST(l.credit AS CHAR) \
             FROM finance_journal_entries e \
             JOIN finance_journal_lines l ON l.entry_id = e.id \
             JOIN finance_accounts a ON a.id = l.account_id \
             WHERE e.business_id = ? AND e.source_type = 'pos_register_entry' \
               AND e.source_id = 501 AND e.status = 'posted' \
             ORDER BY l.debit DESC",
        )
        .bind(business_a)
        .fetch_all(&pool)
        .await?;
        assert_eq!(
            lines,
            vec![
                ("1060-41".into(), "40.250".into(), "0.000".into()),
                ("1050-41".into(), "0.000".into(), "40.250".into()),
            ]
        );
        let foreign: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance_journal_lines l \
             JOIN finance_journal_entries e ON e.id = l.entry_id \
             JOIN finance_accounts a ON a.id = l.account_id \
             WHERE e.business_id IN (?, ?) AND a.business_id <> e.business_id",
        )
        .bind(business_a)
        .bind(business_b)
        .fetch_one(&pool)
        .await?;
        assert_eq!(foreign, 0);
        cleanup(&pool, business_a, business_b).await;
        Ok(())
    }
}
