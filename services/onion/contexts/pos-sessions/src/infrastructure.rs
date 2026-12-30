mod history;
pub use history::legacy::{repair_legacy_history, MAX_MANIFEST_BYTES};
pub use history::repair_due_history;

use onion_platform::auth::PosLocationScope;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::{MySqlPool, MySqlTransaction};
use sqlx::{Connection, Row};

use crate::application::{unique_current, CloseLock, SessionHistoryEvent, SessionRepository};
use crate::domain::{
    prepare_close, CloseCount, CloseSessionInput, CurrencyAmount, CurrencyCash, CurrentSession,
    OpenSessionInput, Session, SessionCash, SessionError,
};

const CURRENCY_PAGE_SIZE: usize = 50;

const SESSION_SELECT: &str = "CAST(id AS SIGNED), CAST(owner_id AS SIGNED), \
    CAST(business_id AS SIGNED), location_id, CAST(staff_id AS SIGNED), status, \
    CAST(opening_cash AS CHAR), CAST(closing_cash AS CHAR), CAST(total_sales AS CHAR), \
    CAST(opened_at AS DATETIME), CAST(closed_at AS DATETIME)";

#[async_trait]
pub trait SessionBaseCurrencyReader: Send + Sync {
    async fn base_currency(
        &self,
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
    ) -> Result<String, String>;
}

#[derive(Clone)]
pub struct SqlxSessionRepository {
    pool: MySqlPool,
    base_currency: Option<Arc<dyn SessionBaseCurrencyReader>>,
}

impl SqlxSessionRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self {
            pool,
            base_currency: None,
        }
    }

    pub fn with_base_currency(mut self, base_currency: Arc<dyn SessionBaseCurrencyReader>) -> Self {
        self.base_currency = Some(base_currency);
        self
    }

    pub fn new_with_base_currency(
        pool: MySqlPool,
        base_currency: Arc<dyn SessionBaseCurrencyReader>,
    ) -> Self {
        Self {
            pool,
            base_currency: Some(base_currency),
        }
    }
}

async fn insert_history_event(
    tx: &mut MySqlTransaction<'_>,
    event: &SessionHistoryEvent,
    occurred: NaiveDateTime,
    allow_duplicate: bool,
) -> Result<(), String> {
    event.validate()?;
    let after = event.after.to_json();
    let recorded_by = if event.recorded_by_user_id > 0 {
        Some(event.recorded_by_user_id)
    } else {
        None
    };
    let mut statement = String::from(
        "INSERT INTO pos_audit_log \
           (business_id, branch_id, terminal_id, session_id, employee_id, pos_user_id, \
            recorded_by_user_id, action, entity_type, entity_id, details, reason, note, \
            before_state, after_state, corrects_id, history_key, ip_address, created_at) \
         VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, '{}', '', '', NULL, ?, NULL, ?, NULL, ?)",
    );
    if allow_duplicate {
        statement.push_str(" ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id)");
    }
    sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
        .bind(event.business_id)
        .bind(event.branch_id)
        .bind(event.terminal_id)
        .bind(event.session_id)
        .bind(event.employee_id)
        .bind(recorded_by)
        .bind(&event.action)
        .bind(&event.entity_type)
        .bind(event.entity_id)
        .bind(after)
        .bind(&event.key)
        .bind(occurred)
        .execute(&mut **tx)
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn parse_money_cents(raw: Option<String>) -> Result<i64, SessionError> {
    let Some(raw) = raw else {
        return Ok(0);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SessionError::Other("invalid monetary amount".to_string()));
    }
    onion_platform::money::from_string(trimmed)
        .ok_or_else(|| SessionError::Other("invalid monetary amount".to_string()))
}

fn decimal_to_float(raw: Option<String>) -> f64 {
    let Some(raw) = raw else {
        return 0.0;
    };
    if raw.is_empty() {
        return 0.0;
    }
    raw.parse::<f64>().unwrap_or(0.0)
}

fn parse_currency_amount(raw: Option<String>) -> Result<CurrencyAmount, SessionError> {
    let Some(raw) = raw else {
        return Ok(CurrencyAmount(0));
    };
    CurrencyAmount::parse(&raw).map_err(|error| SessionError::Other(error.to_string()))
}

fn close_count_from_row(row: &sqlx::mysql::MySqlRow) -> Result<CloseCount, SessionError> {
    let field = |index: usize| {
        row.try_get::<Option<String>, _>(index)
            .map_err(|e| SessionError::Other(e.to_string()))
    };
    let amount = |index| {
        field(index)?
            .map(|raw| parse_currency_amount(Some(raw)))
            .transpose()
    };
    let currency = field(0)?.ok_or_else(|| SessionError::Other("missing close currency".into()))?;
    Ok(CloseCount {
        minor_units: crate::domain::minor_units(&currency),
        currency,
        expected: amount(1)?.ok_or_else(|| SessionError::Other("missing expected count".into()))?,
        counted: amount(2)?,
        difference: amount(3)?,
    })
}

fn session_from_row(row: &sqlx::mysql::MySqlRow) -> Result<Session, SessionError> {
    let opened_at = row
        .try_get::<Option<NaiveDateTime>, _>(9)
        .map_err(|error| SessionError::Other(error.to_string()))?;
    Ok(Session {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|error| SessionError::Other(error.to_string()))?,
        owner_id: row
            .try_get::<i64, _>(1)
            .map_err(|error| SessionError::Other(error.to_string()))?,
        business_id: row
            .try_get::<i64, _>(2)
            .map_err(|error| SessionError::Other(error.to_string()))?,
        location_id: row
            .try_get::<Option<i64>, _>(3)
            .map_err(|error| SessionError::Other(error.to_string()))?,
        staff_id: row
            .try_get::<Option<i64>, _>(4)
            .map_err(|error| SessionError::Other(error.to_string()))?
            .filter(|value| *value != 0),
        opening_float: decimal_to_float(
            row.try_get::<Option<String>, _>(6)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        ),
        closing_float: decimal_to_float(
            row.try_get::<Option<String>, _>(7)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        ),
        total_sales: decimal_to_float(
            row.try_get::<Option<String>, _>(8)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        ),
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(|error| SessionError::Other(error.to_string()))?
            .unwrap_or_default(),
        opened_at,
        closed_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(|error| SessionError::Other(error.to_string()))?,
        created_at: opened_at,
    })
}

async fn release_named_lock(tx: &mut MySqlTransaction<'_>, name: &str) -> Result<(), SessionError> {
    let row = sqlx::query("SELECT RELEASE_LOCK(?)")
        .bind(name)
        .fetch_one(&mut **tx)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
    let released = row
        .try_get::<Option<i64>, _>(0)
        .map_err(|error| SessionError::Other(error.to_string()))?;
    if released != Some(1) {
        return Err(SessionError::Other(format!(
            "mysql lock {:?} was not held by this connection",
            name
        )));
    }
    Ok(())
}

async fn open_locked(
    tx: &mut MySqlTransaction<'_>,
    input: &OpenSessionInput,
    staff_id: i64,
) -> Result<i64, SessionError> {
    let exists_row = sqlx::query(
        "SELECT EXISTS(SELECT 1 FROM pos_sessions \
         WHERE business_id = ? AND staff_id = ? AND status = 'open')",
    )
    .bind(input.business_id)
    .bind(staff_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(|error| SessionError::Other(error.to_string()))?;
    let exists = exists_row
        .try_get::<i64, _>(0)
        .map_err(|error| SessionError::Other(error.to_string()))?;
    if exists == 1 {
        return Err(SessionError::SessionAlreadyOpen);
    }
    let opening = format!("{:.2}", input.opening_float);
    let result = sqlx::query(
        "INSERT INTO pos_sessions \
           (owner_id, business_id, location_id, staff_id, opening_cash, status, opened_at) \
         VALUES (?, ?, ?, ?, ?, 'open', NOW())",
    )
    .bind(input.owner_id)
    .bind(input.business_id)
    .bind(input.location_id)
    .bind(staff_id)
    .bind(opening)
    .execute(&mut **tx)
    .await
    .map_err(|error| SessionError::Other(error.to_string()))?;
    Ok(result.last_insert_id() as i64)
}

async fn open_drawers(
    conn: &mut sqlx::MySqlConnection,
    business_id: i64,
    staff_id: i64,
    lock: bool,
) -> Result<Vec<CurrentSession>, SessionError> {
    let select = "SELECT id, location_id, CAST(opened_at AS DATETIME) FROM pos_sessions
        WHERE business_id = ? AND staff_id = ? AND status = 'open' ORDER BY id LIMIT 2";
    let query = if lock {
        format!("{select} FOR UPDATE")
    } else {
        select.to_owned()
    };
    let rows = sqlx::query_as::<_, (i64, Option<i64>, Option<chrono::NaiveDateTime>)>(
        sqlx::AssertSqlSafe(query.as_str()),
    )
    .bind(business_id)
    .bind(staff_id)
    .fetch_all(conn)
    .await
    .map_err(|error| SessionError::Other(error.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|(id, location_id, opened_at)| CurrentSession {
            id,
            location_id,
            opened_at,
        })
        .collect())
}

#[async_trait]
impl SessionRepository for SqlxSessionRepository {
    async fn list(
        &self,
        business_id: i64,
        locations: PosLocationScope,
    ) -> Result<Vec<Session>, SessionError> {
        let mut query = sqlx::QueryBuilder::new(format!(
            "SELECT {SESSION_SELECT} FROM pos_sessions WHERE business_id = "
        ));
        query.push_bind(business_id);
        match locations {
            PosLocationScope::BusinessWide => {}
            PosLocationScope::Restricted(ids) => {
                if ids.is_empty() {
                    return Ok(Vec::new());
                }
                query.push(" AND location_id IN (");
                let mut values = query.separated(", ");
                for id in ids {
                    values.push_bind(id);
                }
                query.push(")");
            }
        }
        query.push(" ORDER BY opened_at DESC LIMIT 100");
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        let mut sessions = Vec::with_capacity(rows.len());
        for row in &rows {
            sessions.push(session_from_row(row)?);
        }
        Ok(sessions)
    }

    async fn open_for_staff(
        &self,
        business_id: i64,
        staff_id: i64,
    ) -> Result<Vec<CurrentSession>, SessionError> {
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        open_drawers(&mut conn, business_id, staff_id, false).await
    }

    async fn get(&self, business_id: i64, id: i64) -> Result<Session, SessionError> {
        let query =
            format!("SELECT {SESSION_SELECT} FROM pos_sessions WHERE id = ? AND business_id = ?");
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(id)
            .bind(business_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(SessionError::SessionNotFound);
        };
        session_from_row(&row)
    }

    async fn open(&self, input: &OpenSessionInput) -> Result<i64, SessionError> {
        if let Some(location_id) = input.location_id {
            if location_id > 0 {
                let exists = if input.business_id <= 0 || location_id <= 0 {
                    false
                } else {
                    let present = sqlx::query_scalar::<_, i64>(
                        "SELECT EXISTS(SELECT 1 FROM pos_locations WHERE business_id = ? AND id = ?)",
                    )
                    .bind(input.business_id)
                    .bind(location_id)
                    .fetch_one(&self.pool)
                    .await
                    .map_err(|error| SessionError::Other(error.to_string()))?;
                    present != 0
                };
                if !exists {
                    return Err(SessionError::LocationNotFound);
                }
            }
        }
        let staff_id = input.staff_id.unwrap_or(0);
        if !input.any_location
            && !onion_pos_access::infrastructure::may_run_till_at(
                &self.pool,
                input.business_id,
                staff_id,
                input.location_id.unwrap_or(0),
            )
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?
        {
            return Err(SessionError::PermissionDenied);
        }
        let mut conn = self
            .pool
            .acquire()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
            .execute(&mut *conn)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        let mut tx = conn
            .begin()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        let lock_name = format!("pos_session:{}:{}", input.business_id, staff_id);
        let lock_row = sqlx::query("SELECT GET_LOCK(?, 5)")
            .bind(&lock_name)
            .fetch_one(&mut *tx)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        let acquired = lock_row
            .try_get::<Option<i64>, _>(0)
            .map_err(|error| SessionError::Other(error.to_string()))?;
        if acquired != Some(1) {
            return Err(SessionError::Other(
                "session is already being opened".to_string(),
            ));
        }
        let result = open_locked(&mut tx, input, staff_id).await;
        match result {
            Ok(id) => {
                release_named_lock(&mut tx, &lock_name).await?;
                tx.commit()
                    .await
                    .map_err(|error| SessionError::Other(error.to_string()))?;
                Ok(id)
            }
            Err(error) => {
                let _ = release_named_lock(&mut tx, &lock_name).await;
                Err(error)
            }
        }
    }

    async fn close(
        &self,
        input: &CloseSessionInput,
        location_id: Option<i64>,
        lock: CloseLock,
    ) -> Result<Vec<CloseCount>, SessionError> {
        let business_id = if input.business_id == 0 {
            input.owner_id
        } else {
            input.business_id
        };
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        // A locking read waits for writers before InnoDB establishes the cash snapshot.
        // Settlement locks orders first, so the following aggregates must stay nonlocking.
        match lock {
            CloseLock::Current(locations) => {
                // Lock the open set in one pass before any id lookup or cash snapshot.
                let rows = open_drawers(&mut tx, business_id, input.staff_id, true).await?;
                unique_current(&rows, &locations)?
                    .filter(|row| row.id == input.id && row.location_id == location_id)
                    .ok_or(SessionError::SessionNotFound)?;
            }
            CloseLock::ById => {
                sqlx::query(
                    "SELECT id FROM pos_sessions
                     WHERE id = ? AND business_id = ? AND staff_id = ? AND location_id <=> ?
                       AND status = 'open' FOR UPDATE",
                )
                .bind(input.id)
                .bind(business_id)
                .bind(input.staff_id)
                .bind(location_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|error| SessionError::Other(error.to_string()))?
                .ok_or(SessionError::SessionNotFound)?;
            }
        }
        let cash = self.session_cash_on(&mut tx, business_id, input.id).await?;
        let counted = input.closing_amount()?;
        let prepared = prepare_close(&cash, counted, &input.counts)?;
        let counts = prepared.counts;
        let result = sqlx::query(
            "UPDATE pos_sessions SET closing_cash = ?, expected_cash = ?,
                cash_difference = ?, status = 'closed', closed_at = NOW()
             WHERE id = ? AND business_id = ? AND staff_id = ? AND location_id <=> ? AND status = 'open'",
        )
        .bind(onion_platform::money::format_cents(prepared.closing_cents))
        .bind(onion_platform::money::format_cents(prepared.expected_cents))
        .bind(onion_platform::money::format_cents(prepared.difference_cents))
        .bind(input.id)
        .bind(business_id)
        .bind(input.staff_id)
        .bind(location_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
        if result.rows_affected() == 0 {
            return Err(SessionError::SessionNotFound);
        }
        // Closing never fails over the register: one that is not the location's is left out.
        let register: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM pos_terminals WHERE id = ? AND business_id = ? AND branch_id = ?",
        )
        .bind(input.terminal_id)
        .bind(business_id)
        .bind(location_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
        for count in &counts {
            let counted_value = count.counted.map(CurrencyAmount::string);
            let difference_value = count.difference.map(CurrencyAmount::string);
            let inserted = sqlx::query(
                "INSERT INTO pos_session_close_counts \
                   (business_id, session_id, currency, expected, counted, difference, \
                    created_at, history_actor_id, history_branch_id, history_due_at, \
                    history_terminal_id) \
                 SELECT business_id, id, ?, ?, ?, ?, closed_at, ?, location_id, \
                        IF(location_id > 0, NOW(), NULL), ? \
                 FROM pos_sessions WHERE business_id=? AND id=? \
                   AND status='closed' AND closed_at IS NOT NULL",
            )
            .bind(&count.currency)
            .bind(count.expected.string())
            .bind(counted_value)
            .bind(difference_value)
            .bind(if input.staff_id == 0 {
                input.owner_id
            } else {
                input.staff_id
            })
            .bind(register)
            .bind(business_id)
            .bind(input.id)
            .execute(&mut *tx)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
            if inserted.rows_affected() != 1 {
                return Err(SessionError::Other(
                    "missing closed session for currency count".into(),
                ));
            }
        }
        tx.commit()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        Ok(counts)
    }

    async fn close_counts(&self, session: &Session) -> Result<Vec<CloseCount>, SessionError> {
        let mut tx = self.lock_session(session, "closed").await?;
        let mut counts = Vec::new();
        let mut after_id = 0i64;
        loop {
            let rows = sqlx::query(
                "SELECT c.currency, CAST(c.expected AS CHAR), CAST(c.counted AS CHAR), \
                    CAST(c.difference AS CHAR), c.id \
             FROM pos_session_close_counts c \
             JOIN pos_sessions s ON s.id = c.session_id AND s.business_id = c.business_id \
             WHERE c.business_id = ? AND c.session_id = ? AND s.status = 'closed' \
               AND c.id > ? \
             ORDER BY c.id LIMIT ?",
            )
            .bind(session.business_id)
            .bind(session.id)
            .bind(after_id)
            .bind(CURRENCY_PAGE_SIZE as i64)
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
            let full_page = rows.len() == CURRENCY_PAGE_SIZE;
            for row in rows {
                after_id = row
                    .try_get::<i64, _>(4)
                    .map_err(|error| SessionError::Other(error.to_string()))?;
                counts.push(close_count_from_row(&row)?);
            }
            if !full_page {
                break;
            }
        }
        tx.commit()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        Ok(counts)
    }

    async fn count_cash(&self, session: &Session) -> Result<SessionCash, SessionError> {
        let mut tx = self.lock_session(session, &session.status).await?;
        let cash = self
            .session_cash_on(&mut tx, session.business_id, session.id)
            .await?;
        tx.commit()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        Ok(cash)
    }

    async fn session_cash(&self, session: &Session) -> Result<SessionCash, SessionError> {
        if !session.is_open() {
            return self.count_cash(session).await;
        }
        let mut tx = self.lock_session(session, &session.status).await?;
        let mut cash = self
            .session_cash_on(&mut tx, session.business_id, session.id)
            .await?;
        // Read the same locked snapshot as the expected amounts. The Register list
        // is limited to 200 rows; grouping here includes the whole session. Never
        // feed these display totals back into the calculation used to close it.
        let rows = sqlx::query_as::<_, (String, String, String, String)>(
            "SELECT UPPER(TRIM(currency)) AS code, \
                    CASE WHEN type = 'expense' AND supplier_id > 0 THEN 'supplier_payment' \
                         WHEN type = 'cash_in' AND from_place = 'safe' THEN 'top_up' \
                         ELSE type END AS kind, payment_method, CAST(SUM(amount) AS CHAR) \
             FROM (SELECT currency, type, supplier_id, from_place, payment_method, amount, review_status, \
                          COUNT(void_of_id) OVER (PARTITION BY COALESCE(void_of_id, id)) AS reversals \
                   FROM pos_cash_movements \
                   WHERE business_id = ? AND session_id = ? AND branch_id = ?) scoped \
             WHERE reversals = 0 AND type <> 'void' AND review_status <> 'voided' \
             GROUP BY code, kind, payment_method ORDER BY code, kind, payment_method",
        )
        .bind(session.business_id)
        .bind(session.id)
        .bind(session.location_id)
        .fetch_all(&mut *tx)
        .await;
        // Only the display query is optional. Drop this read-only transaction
        // on failure; the authorized cash snapshot was already read successfully.
        let Ok(rows) = rows else {
            return Ok(cash);
        };
        cash.movement_totals = rows
            .into_iter()
            .map(
                |(currency, kind, payment_method, amount)| crate::domain::MovementTotal {
                    currency,
                    kind,
                    payment_method,
                    amount,
                },
            )
            .collect();
        tx.commit()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        Ok(cash)
    }

    async fn deliver_history(&self, session: &Session, replay: bool) -> Result<(), String> {
        let mut conn = self.pool.acquire().await.map_err(|e| e.to_string())?;
        history::deliver_session(
            &mut conn,
            session.business_id,
            session.id,
            session.staff_id.ok_or("missing session staff")?,
            session.location_id,
            replay,
        )
        .await
    }
}

impl SqlxSessionRepository {
    async fn lock_session(
        &self,
        session: &Session,
        status: &str,
    ) -> Result<MySqlTransaction<'static>, SessionError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
        // Legacy closes have no snapshot. New counts must still belong to this staff and branch.
        sqlx::query(
            "SELECT s.id FROM pos_sessions s
             WHERE s.id = ? AND s.business_id = ? AND s.staff_id = ? AND s.location_id <=> ? AND s.status = ?
               AND NOT EXISTS (
                 SELECT 1 FROM pos_session_close_counts c
                 WHERE c.business_id = s.business_id AND c.session_id = s.id
                   AND (c.history_actor_id IS NOT NULL OR c.history_branch_id IS NOT NULL)
                   AND NOT (c.history_actor_id <=> s.staff_id AND c.history_branch_id <=> s.location_id)
               ) FOR SHARE",
        )
            .bind(session.id)
            .bind(session.business_id)
            .bind(session.staff_id)
            .bind(session.location_id)
            .bind(status)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?
            .ok_or(SessionError::SessionNotFound)?;
        Ok(tx)
    }

    async fn session_cash_on(
        &self,
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
        session_id: i64,
    ) -> Result<SessionCash, SessionError> {
        let row = sqlx::query(
            "SELECT CAST(COALESCE(s.opening_cash, 0) AS CHAR), \
                    UPPER(TRIM(COALESCE(l.currency, ''))) \
             FROM pos_sessions s \
             LEFT JOIN pos_locations l ON l.id = s.location_id AND l.business_id = s.business_id \
             WHERE s.id = ? AND s.business_id = ?",
        )
        .bind(session_id)
        .bind(business_id)
        .fetch_optional(&mut *connection)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
        let Some(row) = row else {
            return Err(SessionError::SessionNotFound);
        };
        let opening_float = parse_money_cents(
            row.try_get::<Option<String>, _>(0)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        )?;
        let location_currency = row
            .try_get::<Option<String>, _>(1)
            .map_err(|error| SessionError::Other(error.to_string()))?
            .unwrap_or_default();
        let currency = self
            .session_currency(connection, business_id, &location_currency)
            .await?;
        let mut cash = SessionCash {
            currency,
            opening_float,
            ..Default::default()
        };

        let row = sqlx::query(
            "SELECT CAST(COALESCE(SUM(COALESCE(o.cash_amount, \
                    CASE WHEN o.payment_method = 'cash' THEN o.total ELSE 0 END)), 0) AS CHAR) \
             FROM pos_orders o \
             WHERE o.business_id = ? AND o.session_id = ? \
               AND o.payment_status IN ('paid', 'refunded') \
               AND NOT EXISTS ( \
                 SELECT 1 FROM pos_order_cash_lines c \
                 WHERE c.business_id = o.business_id AND c.order_id = o.id \
               )",
        )
        .bind(business_id)
        .bind(session_id)
        .fetch_one(&mut *connection)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
        cash.cash_sales = parse_money_cents(
            row.try_get::<Option<String>, _>(0)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        )?;

        // A refund that does not say how much of it was cash counts as all cash on
        // a cash order and as none on any other.
        let row = sqlx::query(
            "SELECT CAST(COALESCE(SUM(COALESCE(r.cash_amount, \
                    CASE WHEN o.payment_method = 'cash' THEN r.amount ELSE 0 END)), 0) AS CHAR) \
             FROM pos_refunds r \
             JOIN pos_orders o ON o.id = r.order_id AND o.business_id = r.business_id \
             WHERE r.business_id = ? AND COALESCE(r.session_id, o.session_id) = ?",
        )
        .bind(business_id)
        .bind(session_id)
        .fetch_one(&mut *connection)
        .await
        .map_err(|error| SessionError::Other(error.to_string()))?;
        cash.cash_refunds = parse_money_cents(
            row.try_get::<Option<String>, _>(0)
                .map_err(|error| SessionError::Other(error.to_string()))?,
        )?;

        Self::add_drawer_movements(connection, business_id, session_id, &mut cash).await?;
        Self::add_sale_cash_lines(connection, business_id, session_id, &mut cash).await?;
        Ok(cash)
    }

    async fn session_currency(
        &self,
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
        location_currency: &str,
    ) -> Result<String, SessionError> {
        if !location_currency.is_empty() {
            return Ok(location_currency.to_string());
        }
        let Some(reader) = &self.base_currency else {
            return Err(SessionError::Other(
                "pos sessions: base currency reader is not configured".to_string(),
            ));
        };
        reader
            .base_currency(connection, business_id)
            .await
            .map_err(|error| {
                if error == "sql: no rows in result set" {
                    SessionError::SessionNotFound
                } else {
                    SessionError::Other(error)
                }
            })
    }

    async fn add_drawer_movements(
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
        session_id: i64,
        cash: &mut SessionCash,
    ) -> Result<(), SessionError> {
        let mut after: Option<String> = None;
        loop {
            // A row that undoes an entry takes its amount off the figure the
            // entry was counted in, so an undone drop is not shown as cash in.
            let rows = sqlx::query(
                "SELECT UPPER(TRIM(currency)), \
                        CAST(COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? \
                            AND to_place = 'safe' THEN amount ELSE 0 END), 0) AS CHAR), \
                        CAST(COALESCE(SUM(CASE WHEN to_place = 'drawer' AND to_place_id = ? \
                            AND from_place <> 'exchange' THEN amount ELSE 0 END), 0) AS CHAR), \
                        CAST(COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? \
                            AND to_place NOT IN ('safe', 'exchange') THEN amount ELSE 0 END), 0) AS CHAR), \
                        CAST(COALESCE(SUM(CASE WHEN from_place = 'exchange' AND to_place = 'drawer' \
                            AND to_place_id = ? THEN amount ELSE 0 END), 0) AS CHAR), \
                        CAST(COALESCE(SUM(CASE WHEN from_place = 'drawer' AND from_place_id = ? \
                            AND to_place = 'exchange' THEN amount ELSE 0 END), 0) AS CHAR) \
                 FROM (SELECT business_id, session_id, currency, \
                         IF(void_of_id IS NULL, amount, -amount) amount, \
                         IF(void_of_id IS NULL, from_place, to_place) from_place, \
                         IF(void_of_id IS NULL, from_place_id, to_place_id) from_place_id, \
                         IF(void_of_id IS NULL, to_place, from_place) to_place, \
                         IF(void_of_id IS NULL, to_place_id, from_place_id) to_place_id \
                       FROM pos_cash_movements) m \
                 WHERE business_id = ? AND session_id = ? \
                   AND (? IS NULL OR UPPER(TRIM(currency)) > ?) \
                 GROUP BY UPPER(TRIM(currency)) \
                 ORDER BY UPPER(TRIM(currency)) \
                 LIMIT ?",
            )
            .bind(session_id)
            .bind(session_id)
            .bind(session_id)
            .bind(session_id)
            .bind(session_id)
            .bind(business_id)
            .bind(session_id)
            .bind(after.as_deref())
            .bind(after.as_deref())
            .bind(CURRENCY_PAGE_SIZE as i64)
            .fetch_all(&mut *connection)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
            let full_page = rows.len() == CURRENCY_PAGE_SIZE;
            for row in rows {
                let code = row
                    .try_get::<Option<String>, _>(0)
                    .map_err(|error| SessionError::Other(error.to_string()))?
                    .unwrap_or_default();
                if full_page {
                    after = Some(code.clone());
                }
                let drops = parse_currency_amount(
                    row.try_get::<Option<String>, _>(1)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                let ins = parse_currency_amount(
                    row.try_get::<Option<String>, _>(2)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                let outs = parse_currency_amount(
                    row.try_get::<Option<String>, _>(3)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                let swaps_in = parse_currency_amount(
                    row.try_get::<Option<String>, _>(4)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                let swaps_out = parse_currency_amount(
                    row.try_get::<Option<String>, _>(5)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                if code == cash.currency {
                    cash.drops = drops.to_cents();
                    cash.paid_ins = ins.to_cents();
                    cash.paid_outs = outs.to_cents();
                    cash.swaps_in = swaps_in.to_cents();
                    cash.swaps_out = swaps_out.to_cents();
                    continue;
                }
                cash.other_currencies.push(CurrencyCash {
                    currency: code,
                    cash_in: CurrencyAmount(ins.0 + swaps_in.0),
                    cash_out: CurrencyAmount(drops.0 + outs.0 + swaps_out.0),
                });
            }
            if !full_page {
                break;
            }
        }
        Ok(())
    }

    async fn add_sale_cash_lines(
        connection: &mut sqlx::MySqlConnection,
        business_id: i64,
        session_id: i64,
        cash: &mut SessionCash,
    ) -> Result<(), SessionError> {
        let mut after: Option<String> = None;
        loop {
            let rows = sqlx::query(
                "SELECT UPPER(TRIM(c.currency)), \
                        CAST(COALESCE(SUM(CASE WHEN c.direction = 'tendered' THEN c.amount ELSE 0 END), 0) AS CHAR), \
                        CAST(COALESCE(SUM(CASE WHEN c.direction = 'change' THEN c.amount ELSE 0 END), 0) AS CHAR) \
                 FROM pos_order_cash_lines c \
                 JOIN pos_orders o ON o.id = c.order_id AND o.business_id = c.business_id \
                 WHERE c.business_id = ? AND o.session_id = ? \
                   AND o.payment_status IN ('paid', 'refunded') \
                   AND (? IS NULL OR UPPER(TRIM(c.currency)) > ?) \
                 GROUP BY UPPER(TRIM(c.currency)) \
                 ORDER BY UPPER(TRIM(c.currency)) \
                 LIMIT ?",
            )
            .bind(business_id)
            .bind(session_id)
            .bind(after.as_deref())
            .bind(after.as_deref())
            .bind(CURRENCY_PAGE_SIZE as i64)
            .fetch_all(&mut *connection)
            .await
            .map_err(|error| SessionError::Other(error.to_string()))?;
            let full_page = rows.len() == CURRENCY_PAGE_SIZE;
            for row in rows {
                let code = row
                    .try_get::<Option<String>, _>(0)
                    .map_err(|error| SessionError::Other(error.to_string()))?
                    .unwrap_or_default();
                if full_page {
                    after = Some(code.clone());
                }
                let cash_in = parse_currency_amount(
                    row.try_get::<Option<String>, _>(1)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                let cash_out = parse_currency_amount(
                    row.try_get::<Option<String>, _>(2)
                        .map_err(|error| SessionError::Other(error.to_string()))?,
                )?;
                if code == cash.currency {
                    cash.cash_sales += CurrencyAmount(cash_in.0 - cash_out.0).to_cents();
                    continue;
                }
                cash.add_other(&code, cash_in, cash_out);
            }
            if !full_page {
                break;
            }
        }
        Ok(())
    }
}
