use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use onion_platform::booking_outbox::{contact_dedupe_key, contact_payload, CustomerContact};
use sqlx::mysql::{MySqlPool, MySqlTransaction};
use sqlx::{Connection, Row};

use crate::application::GiftCardRepository;
use crate::domain::{GiftCard, GiftCardError, GiftCardInput, RedeemInput};

#[derive(Clone)]
pub struct SqlxGiftCardRepository {
    pool: MySqlPool,
}

impl SqlxGiftCardRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// Mirrors the CRM customer link event handler.
    pub async fn link_customer_to_gift_card(
        &self,
        business_id: i64,
        gift_card_id: i64,
        customer_id: i64,
    ) -> Result<(), String> {
        sqlx::query("UPDATE pos_gift_cards SET customer_id = ? WHERE business_id = ? AND id = ?")
            .bind(Some(customer_id))
            .bind(business_id)
            .bind(gift_card_id)
            .execute(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }
}

const GIFT_CARD_COLUMNS: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), customer_id, code, CAST(initial_amount AS CHAR), \
    CAST(current_balance AS CHAR), customer_name, customer_email, CAST(is_active AS SIGNED), \
    CAST(expires_at AS DATETIME), CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

fn format_decimal(cents: i64) -> String {
    onion_platform::money::format_cents(cents)
}

fn decimal_to_cents(raw: Option<String>) -> Result<i64, GiftCardError> {
    let Some(raw) = raw else {
        return Ok(0);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    onion_platform::money::from_string(trimmed)
        .ok_or_else(|| GiftCardError::Other("invalid monetary amount".to_string()))
}

fn decimal_to_float(raw: Option<String>) -> f64 {
    match decimal_to_cents(raw) {
        Ok(cents) => cents as f64 / 100.0,
        Err(_) => 0.0,
    }
}

fn dollars_to_cents(dollars: f64) -> Result<i64, GiftCardError> {
    if !dollars.is_finite() {
        return Err(GiftCardError::Other("invalid monetary amount".to_string()));
    }
    Ok((dollars * 100.0).round() as i64)
}

fn parse_expires_at(raw: &str) -> Option<NaiveDateTime> {
    if raw.is_empty() {
        return None;
    }
    if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return date.and_hms_opt(0, 0, 0);
    }
    if let Ok(parsed) = DateTime::parse_from_rfc3339(raw) {
        return parsed.with_timezone(&Utc).date_naive().and_hms_opt(0, 0, 0);
    }
    None
}

fn gift_card_from_row(row: &sqlx::mysql::MySqlRow) -> Result<GiftCard, GiftCardError> {
    Ok(GiftCard {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
        customer_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(|error| GiftCardError::Other(error.to_string()))?
            .unwrap_or(0),
        code: row
            .try_get::<Option<String>, _>(4)
            .map_err(|error| GiftCardError::Other(error.to_string()))?
            .unwrap_or_default(),
        initial_amount: decimal_to_float(
            row.try_get::<Option<String>, _>(5)
                .map_err(|error| GiftCardError::Other(error.to_string()))?,
        ),
        current_balance: decimal_to_float(
            row.try_get::<Option<String>, _>(6)
                .map_err(|error| GiftCardError::Other(error.to_string()))?,
        ),
        customer_name: row
            .try_get::<Option<String>, _>(7)
            .map_err(|error| GiftCardError::Other(error.to_string()))?
            .unwrap_or_default(),
        customer_email: row
            .try_get::<Option<String>, _>(8)
            .map_err(|error| GiftCardError::Other(error.to_string()))?
            .unwrap_or_default(),
        is_active: row
            .try_get::<Option<i64>, _>(9)
            .map_err(|error| GiftCardError::Other(error.to_string()))?
            .map(|value| value != 0)
            .unwrap_or(false),
        expires_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(11)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(12)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
    })
}

async fn lock_paid_order(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    order_id: i64,
    amount_cents: i64,
) -> Result<String, GiftCardError> {
    let row = sqlx::query(
        "SELECT CAST(total AS CHAR), payment_status FROM pos_orders \
         WHERE business_id = ? AND id = ? FOR UPDATE",
    )
    .bind(business_id)
    .bind(order_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| GiftCardError::Other(error.to_string()))?;
    let Some(row) = row else {
        return Err(GiftCardError::InvalidTender);
    };
    let total_string = row
        .try_get::<Option<String>, _>(0)
        .map_err(|error| GiftCardError::Other(error.to_string()))?;
    let payment_status = row
        .try_get::<Option<String>, _>(1)
        .map_err(|error| GiftCardError::Other(error.to_string()))?
        .unwrap_or_default();
    let order_total = decimal_to_cents(total_string)?;
    if payment_status != "paid" || order_total < amount_cents {
        return Err(GiftCardError::InvalidTender);
    }
    let order_ref = format!("order:{order_id}");
    let issued_row = sqlx::query(
        "SELECT CAST(COALESCE(SUM(amount), 0) AS CHAR) \
         FROM pos_gift_card_transactions \
         WHERE business_id = ? AND type = 'issue' AND order_ref = ?",
    )
    .bind(business_id)
    .bind(&order_ref)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| GiftCardError::Other(error.to_string()))?;
    let issued = decimal_to_cents(
        issued_row
            .try_get::<Option<String>, _>(0)
            .map_err(|error| GiftCardError::Other(error.to_string()))?,
    )?;
    if issued + amount_cents > order_total {
        return Err(GiftCardError::InvalidTender);
    }
    Ok(order_ref)
}

fn db_error(error: sqlx::Error) -> GiftCardError {
    eprintln!("gift card settlement failed: {error}");
    GiftCardError::Other(error.to_string())
}

async fn lock_gift_card_order(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    order_id: i64,
    amount_cents: i64,
) -> Result<String, GiftCardError> {
    let row = sqlx::query(
        "SELECT CAST(total AS CHAR), status, session_id, payment_status FROM pos_orders \
         WHERE business_id = ? AND id = ? FOR UPDATE",
    )
    .bind(business_id)
    .bind(order_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_error)?;
    let Some(row) = row else {
        return Err(GiftCardError::InvalidOrder);
    };
    let total_string = row.try_get::<Option<String>, _>(0).map_err(db_error)?;
    let status = row
        .try_get::<Option<String>, _>(1)
        .map_err(db_error)?
        .unwrap_or_default();
    let session = row.try_get::<Option<i64>, _>(2).map_err(db_error)?;
    let payment = row.try_get::<Option<String>, _>(3).map_err(db_error)?;
    if matches!(status.as_str(), "cancelled" | "refunded" | "voided")
        || (session.is_some_and(|id| id > 0) && payment.as_deref() != Some("paid"))
        || amount_cents <= 0
    {
        return Err(GiftCardError::InvalidOrder);
    }
    // Check under the order lock before debiting a second card on an atomic sale.
    if sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM pos_audit_log WHERE business_id=? AND entity_id=?
            AND entity_type='order' AND action='gift_card.settled' LIMIT 1",
    )
    .bind(business_id)
    .bind(order_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_error)?
    .is_some()
    {
        return Err(GiftCardError::InvalidOrder);
    }
    let order_total = decimal_to_cents(total_string)?;
    if order_total <= 0 || amount_cents > order_total {
        return Err(GiftCardError::InvalidOrder);
    }
    let order_ref = format!("order:{order_id}");
    let redeemed_row = sqlx::query(
        "SELECT CAST(COALESCE(SUM(amount), 0) AS CHAR) \
         FROM pos_gift_card_transactions \
         WHERE business_id = ? AND type = 'redeem' AND order_ref = ?",
    )
    .bind(business_id)
    .bind(&order_ref)
    .fetch_one(&mut **tx)
    .await
    .map_err(db_error)?;
    let redeemed = decimal_to_cents(
        redeemed_row
            .try_get::<Option<String>, _>(0)
            .map_err(db_error)?,
    )?;
    if redeemed + amount_cents > order_total {
        return Err(GiftCardError::InvalidOrder);
    }
    Ok(order_ref)
}

async fn publish_contact_outbox(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    gift_card_id: i64,
    input: &GiftCardInput,
) -> Result<(), GiftCardError> {
    if business_id <= 0 || gift_card_id <= 0 {
        return Err(GiftCardError::Other(
            "eventbus: incomplete fact \"customer_contact_captured\"".to_string(),
        ));
    }
    let contact = CustomerContact {
        name: &input.customer_name,
        email: &input.customer_email,
        phone: "",
    };
    let payload = contact_payload(&contact);
    let dedupe_key = contact_dedupe_key("pos_gift_card", gift_card_id, &payload);
    if dedupe_key.len() > 191 {
        return Err(GiftCardError::Other(
            "eventbus: dedupe key exceeds 191 bytes".to_string(),
        ));
    }
    if dedupe_key.len() > 187 {
        return Err(GiftCardError::Other(
            "pos fact dedupe key exceeds archive capacity".to_string(),
        ));
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO pos_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, 'customer_contact_captured', 'pos_gift_card', ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(gift_card_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| GiftCardError::Other(error.to_string()))?;
    Ok(())
}

fn is_duplicate_key(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .map(|db| db.is_unique_violation())
        .unwrap_or(false)
}

#[async_trait]
impl GiftCardRepository for SqlxGiftCardRepository {
    async fn list(&self, business_id: i64) -> Result<Vec<GiftCard>, GiftCardError> {
        let query = format!(
            "SELECT {GIFT_CARD_COLUMNS} FROM pos_gift_cards \
             WHERE business_id = ? ORDER BY created_at DESC LIMIT 200"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .fetch_all(&self.pool)
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(gift_card_from_row(row)?);
        }
        Ok(items)
    }

    async fn create_for_owner(
        &self,
        business_id: i64,
        owner_id: i64,
        input: &GiftCardInput,
    ) -> Result<i64, GiftCardError> {
        let expires_at = parse_expires_at(&input.expires_at);
        let amount_cents = dollars_to_cents(input.initial_amount)?;
        let amount_string = format_decimal(amount_cents);
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        let order_ref =
            lock_paid_order(&mut tx, business_id, input.paid_order_id, amount_cents).await?;
        let customer_name = if input.customer_name.is_empty() {
            None
        } else {
            Some(input.customer_name.as_str())
        };
        let customer_email = if input.customer_email.is_empty() {
            None
        } else {
            Some(input.customer_email.as_str())
        };
        let result = sqlx::query(
            "INSERT INTO pos_gift_cards \
               (owner_id, business_id, customer_id, code, initial_amount, current_balance, \
                customer_name, customer_email, expires_at) \
             VALUES (?, ?, NULL, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(business_id)
        .bind(&input.code)
        .bind(&amount_string)
        .bind(&amount_string)
        .bind(customer_name)
        .bind(customer_email)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(|error| {
            if is_duplicate_key(&error) {
                GiftCardError::CodeExists
            } else {
                GiftCardError::Other(error.to_string())
            }
        })?;
        let id = result.last_insert_id() as i64;
        publish_contact_outbox(&mut tx, business_id, id, input).await?;
        sqlx::query(
            "INSERT INTO pos_gift_card_transactions \
               (gift_card_id, owner_id, business_id, type, order_ref, amount, balance_after, created_by) \
             VALUES (?, ?, ?, 'issue', ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(owner_id)
        .bind(business_id)
        .bind(order_ref)
        .bind(&amount_string)
        .bind(&amount_string)
        .bind(owner_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| GiftCardError::Other(error.to_string()))?;
        tx.commit()
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        Ok(id)
    }

    async fn get_by_code(&self, business_id: i64, code: &str) -> Result<GiftCard, GiftCardError> {
        let query = format!(
            "SELECT {GIFT_CARD_COLUMNS} FROM pos_gift_cards WHERE business_id = ? AND code = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(code)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(GiftCardError::NotFound);
        };
        gift_card_from_row(&row)
    }

    async fn redeem_for_order(
        &self,
        business_id: i64,
        actor_id: i64,
        input: &RedeemInput,
    ) -> Result<GiftCard, GiftCardError> {
        let amount_cents = dollars_to_cents(input.amount)?;
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut *conn)
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        let mut tx = conn
            .begin()
            .await
            .map_err(|error| GiftCardError::Other(error.to_string()))?;
        let order_ref =
            lock_gift_card_order(&mut tx, business_id, input.order_id, amount_cents).await?;
        let card = debit(
            &mut tx,
            business_id,
            actor_id,
            &order_ref,
            &input.code,
            amount_cents,
            None,
        )
        .await?;
        tx.commit().await.map_err(db_error)?;
        Ok(card)
    }
}

/// The caller holds the order lock until settlement commits.
pub async fn has_redemption(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    order_id: i64,
) -> Result<bool, GiftCardError> {
    Ok(sqlx::query(
        "SELECT 1 FROM pos_gift_card_transactions
        WHERE business_id=? AND type='redeem' AND order_ref=? LIMIT 1",
    )
    .bind(business_id)
    .bind(format!("order:{order_id}"))
    .fetch_optional(&mut **tx)
    .await
    .map_err(db_error)?
    .is_some())
}

pub async fn redeem_tenders(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    actor_id: i64,
    order_id: i64,
    gifts: &[(String, i64)],
) -> Result<(), GiftCardError> {
    // Resolve using MySQL's collation before locking, so aliases share one debit.
    let mut cards = std::collections::BTreeMap::new();
    for (code, amount) in gifts {
        if *amount <= 0 {
            return Err(GiftCardError::InvalidTender);
        }
        let id: i64 =
            sqlx::query_scalar("SELECT id FROM pos_gift_cards WHERE business_id=? AND code=?")
                .bind(business_id)
                .bind(code)
                .fetch_optional(&mut **tx)
                .await
                .map_err(db_error)?
                .ok_or(GiftCardError::NotFound)?;
        let (_, cents) = cards.entry(id).or_insert((code, 0_i64));
        *cents = cents
            .checked_add(*amount)
            .ok_or(GiftCardError::InvalidTender)?;
    }
    let order_ref = format!("order:{order_id}");
    for (id, (code, amount)) in cards {
        debit(
            tx,
            business_id,
            actor_id,
            &order_ref,
            code,
            amount,
            Some(id),
        )
        .await?;
    }
    Ok(())
}

async fn debit(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    actor_id: i64,
    order_ref: &str,
    code: &str,
    amount_cents: i64,
    expected_id: Option<i64>,
) -> Result<GiftCard, GiftCardError> {
    let query = format!(
        "SELECT {GIFT_CARD_COLUMNS} FROM pos_gift_cards \
             WHERE business_id = ? AND code = ? FOR UPDATE"
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
        .bind(business_id)
        .bind(code)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db_error)?;
    let Some(row) = row else {
        return Err(GiftCardError::NotFound);
    };
    let mut card = gift_card_from_row(&row)?;
    if expected_id.is_some_and(|id| id != card.id) {
        return Err(GiftCardError::InvalidTender);
    }
    if !card.is_active {
        return Err(GiftCardError::Inactive);
    }
    if let Some(expires_at) = card.expires_at {
        let valid_through = expires_at + Duration::days(1);
        if Utc::now().naive_utc() >= valid_through {
            return Err(GiftCardError::Expired);
        }
    }
    let balance_cents = decimal_to_cents(row.try_get::<Option<String>, _>(6).map_err(db_error)?)?;
    if balance_cents < amount_cents {
        return Err(GiftCardError::InsufficientBalance);
    }
    let new_balance_cents = balance_cents - amount_cents;
    let new_balance = format_decimal(new_balance_cents);
    sqlx::query("UPDATE pos_gift_cards SET current_balance = ? WHERE id = ? AND business_id = ?")
        .bind(&new_balance)
        .bind(card.id)
        .bind(business_id)
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    sqlx::query(
            "INSERT INTO pos_gift_card_transactions \
               (gift_card_id, owner_id, business_id, type, order_ref, amount, balance_after, created_by) \
             VALUES (?, ?, ?, 'redeem', ?, ?, ?, ?)",
        )
        .bind(card.id)
        .bind(card.owner_id)
        .bind(business_id)
        .bind(order_ref)
        .bind(format_decimal(amount_cents))
        .bind(&new_balance)
        .bind(actor_id)
        .execute(&mut **tx)
        .await
        .map_err(db_error)?;
    card.current_balance = new_balance_cents as f64 / 100.0;
    Ok(card)
}

#[derive(serde::Deserialize, Default)]
struct GiftCardLinkedEvent {
    #[serde(default)]
    source_type: String,
    #[serde(default)]
    source_id: i64,
    #[serde(default)]
    customer_id: i64,
}

pub struct GiftCardLinkSubscriber {
    repository: SqlxGiftCardRepository,
}

impl GiftCardLinkSubscriber {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            repository: SqlxGiftCardRepository::new(pool),
        }
    }
}

#[async_trait::async_trait]
impl onion_platform::eventbus::EventSubscriber for GiftCardLinkSubscriber {
    async fn dispatch_event(&self, event: &onion_platform::eventbus::Event) -> Result<(), String> {
        if event.event_type != "crm_customer_linked" {
            return Ok(());
        }
        let linked: GiftCardLinkedEvent = serde_json::from_str(&event.payload)
            .map_err(|error| format!("decode crm customer link event: {error}"))?;
        if linked.source_type != "pos_gift_card" {
            return Ok(());
        }
        if event.business_id <= 0 || linked.source_id <= 0 || linked.customer_id <= 0 {
            return Err(
                "crm customer link event requires positive business, source, and customer ids"
                    .to_string(),
            );
        }
        self.repository
            .link_customer_to_gift_card(event.business_id, linked.source_id, linked.customer_id)
            .await
    }
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn gift_card_checkout_reads_expiry_and_nullable_timestamps() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    let id = sqlx::query(
        "INSERT INTO pos_gift_cards (owner_id,business_id,code,expires_at,updated_at)
         VALUES (71,71,UUID(),'2030-03-04 00:00:00',NULL)",
    )
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    let row = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT {GIFT_CARD_COLUMNS} FROM pos_gift_cards WHERE business_id=71 AND id=? FOR UPDATE"
    )))
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let card = gift_card_from_row(&row).unwrap();
    assert_eq!(card.expires_at, parse_expires_at("2030-03-04"));
    assert!(card.created_at.is_some());
    assert!(card.updated_at.is_none());
    tx.rollback().await
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn cash_settlement_blocks_legacy_predebit_but_allows_paid_orders() -> sqlx::Result<()> {
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let repo = SqlxGiftCardRepository::new(pool.clone());
    let code: String = sqlx::query_scalar("SELECT UUID()").fetch_one(&pool).await?;
    let card = sqlx::query(
        "INSERT INTO pos_gift_cards(owner_id,business_id,code,current_balance) VALUES(71,71,?,10)",
    )
    .bind(&code)
    .execute(&pool)
    .await?
    .last_insert_id();
    let id = sqlx::query("INSERT INTO pos_orders(owner_id,business_id,session_id,order_number,status,total) VALUES(71,71,10,UUID(),'pending',10)")
        .execute(&pool).await?.last_insert_id();
    let input = RedeemInput {
        order_id: id.try_into().unwrap(),
        amount: 3.5,
        code,
    };
    let blocked = repo.redeem_for_order(71, 71, &input).await;
    sqlx::query(
        "UPDATE pos_orders SET payment_status='paid',status='paid' WHERE business_id=71 AND id=?",
    )
    .bind(id)
    .execute(&pool)
    .await?;
    let paid = repo.redeem_for_order(71, 71, &input).await;
    sqlx::query("DELETE FROM pos_gift_card_transactions WHERE business_id=71 AND gift_card_id=?")
        .bind(card)
        .execute(&pool)
        .await?;
    sqlx::query("DELETE FROM pos_gift_cards WHERE business_id=71 AND id=?")
        .bind(card)
        .execute(&pool)
        .await?;
    sqlx::query("DELETE FROM pos_orders WHERE business_id=71 AND id=?")
        .bind(id)
        .execute(&pool)
        .await?;
    assert!(matches!(blocked, Err(GiftCardError::InvalidOrder)));
    assert_eq!(paid.unwrap().current_balance, 6.5);
    Ok(())
}

#[cfg(test)]
pub(crate) async fn gift_test_pool() -> sqlx::Result<MySqlPool> {
    let pool = sqlx::mysql::MySqlPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap())
        .await?;
    for table in [
        "pos_gift_cards",
        "pos_gift_card_transactions",
        "pos_orders",
        "pos_audit_log",
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "CREATE TEMPORARY TABLE test_{table} SELECT * FROM {table} LIMIT 0; \
             ALTER TABLE test_{table} RENAME TO {table};"
        )))
        .execute(&pool)
        .await?;
    }
    Ok(pool)
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn stored_cards_can_be_listed_found_and_redeemed() -> sqlx::Result<()> {
    let pool = gift_test_pool().await?;
    sqlx::raw_sql(
        "INSERT INTO pos_gift_cards(id,owner_id,business_id,code,initial_amount,current_balance,is_active,expires_at,created_at) VALUES
         (1,71,71,'OLD',10,10,TRUE,'2020-01-01','2026-01-01'),(2,71,71,'NEW',20,20,TRUE,NULL,'2026-01-02'),
         (3,72,72,'FOREIGN',30,30,TRUE,NULL,'2026-01-03');
         INSERT INTO pos_orders(id,owner_id,business_id,order_number,status,total) VALUES(5,71,71,'A','pending',50);",
    )
    .execute(&pool)
    .await?;
    let repository = SqlxGiftCardRepository::new(pool);
    let cards = repository.list(71).await.unwrap();
    assert_eq!(cards.iter().map(|c| c.id).collect::<Vec<_>>(), [2, 1]);
    assert!(cards[0].created_at.is_some() && cards[1].expires_at.is_some());
    assert!(matches!(
        repository.get_by_code(71, "FOREIGN").await,
        Err(GiftCardError::NotFound)
    ));
    let redeem = |code: &str, amount| RedeemInput {
        order_id: 5,
        code: code.into(),
        amount,
    };
    let card = repository
        .redeem_for_order(71, 9, &redeem("NEW", 7.5))
        .await
        .unwrap();
    assert_eq!(card.current_balance, 12.5);
    let stored = repository.get_by_code(71, "NEW").await.unwrap();
    assert_eq!(stored.current_balance, 12.5);
    assert!(matches!(
        repository
            .redeem_for_order(71, 9, &redeem("NEW", 12.51))
            .await,
        Err(GiftCardError::InsufficientBalance)
    ));
    assert!(matches!(
        repository
            .redeem_for_order(71, 9, &redeem("OLD", 1.0))
            .await,
        Err(GiftCardError::Expired)
    ));
    Ok(())
}
