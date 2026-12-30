pub mod flags;
pub mod people;
mod search;

use crate::domain::{encode, history_event, Filter, Visibility};
use sqlx::{MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::pos::audit::v1::types::{AuditLog, ListAuditResponse};

/// The person's account name, when the business is or was theirs to work in.
const ACCOUNT_NAME: &str = "(SELECT u.full_name FROM users u JOIN businesses b ON b.id=l.business_id WHERE u.id=l.employee_id AND (b.owner_id=u.id
                OR EXISTS(SELECT 1 FROM authorization_business_members m WHERE m.business_id=b.id AND m.user_id=u.id)))";

/// How long one page may take to find. A search by amount or person reads every line of its days.
const SEARCH_LIMIT_MS: u32 = 10_000;
/// ER_QUERY_TIMEOUT
const MYSQL_TOOK_TOO_LONG: u16 = 3024;

pub fn took_too_long(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|db| db.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>())
        .is_some_and(|db| db.number() == MYSQL_TOOK_TOO_LONG)
}

pub struct Logs(pub MySqlPool);
impl Logs {
    pub async fn places(&self, b: i64, location: i64, terminal: i64) -> sqlx::Result<bool> {
        for (id, sql) in [
            (
                location,
                "SELECT id FROM pos_locations WHERE business_id=? AND id=?",
            ),
            (
                terminal,
                "SELECT id FROM pos_terminals WHERE business_id=? AND id=?",
            ),
        ] {
            if id > 0
                && sqlx::query(sql)
                    .bind(b)
                    .bind(id)
                    .fetch_optional(&self.0)
                    .await?
                    .is_none()
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
    pub async fn page(
        &self,
        b: i64,
        f: Filter,
        visibility: &Visibility,
    ) -> sqlx::Result<ListAuditResponse> {
        self.page_within(SEARCH_LIMIT_MS, b, f, visibility).await
    }
    /// One page, or an error when it is not found in time: never a part of it, nor an empty one.
    pub(crate) async fn page_within(
        &self,
        limit_ms: u32,
        b: i64,
        f: Filter,
        visibility: &Visibility,
    ) -> sqlx::Result<ListAuditResponse> {
        let applied = f.applied();
        let r = &f.req;
        let reviewer = search::reviewer();
        // What stock cost, and whether the server held an entry that a till gave up, are for the
        // people who read the whole History, not for a cashier who reads their own lines.
        let own = matches!(visibility, Visibility::Own { .. });
        let state = |column: &str| {
            if own {
                format!("CAST(JSON_REMOVE(l.{column},'$.cost','$.cost_currency','$.entry_state','$.stock_use_id') AS CHAR) {column}")
            } else {
                format!("CAST(l.{column} AS CHAR) {column}")
            }
        };
        let (details, before, after) = (
            state("details"),
            state("before_state"),
            state("after_state"),
        );
        let mut q=QueryBuilder::new(format!("SELECT /*+ MAX_EXECUTION_TIME({limit_ms}) */ l.id,l.business_id,l.branch_id,l.terminal_id,l.session_id,l.employee_id,l.pos_user_id,l.recorded_by_user_id,
            l.action,l.entity_type,l.entity_id,{details},l.reason,l.note,{before},
            {after},l.corrects_id,l.ip_address,CAST(l.created_at AS DATETIME) AS created_at,pu.name employee_name,
            {ACCOUNT_NAME} account_name,{reviewer} reviewer_name
            FROM pos_audit_log l
            LEFT JOIN pos_users pu ON pu.business_id=l.business_id AND pu.user_id=l.employee_id AND pu.location_id=l.branch_id WHERE l.business_id="));
        q.push_bind(b)
            .push(" AND l.created_at>=")
            .push_bind(f.from)
            .push(" AND l.created_at<")
            .push_bind(f.to);
        search::visible(&mut q, visibility);
        for (key, id) in [
            ("terminal_id", r.terminal_id),
            ("employee_id", r.employee_id),
        ] {
            if id > 0 {
                q.push(" AND l.").push(key).push("=").push_bind(id);
            }
        }
        search::group(&mut q, r.group.trim());
        for (key, v) in [
            ("action", r.action.trim()),
            ("entity_type", r.entity_type.trim()),
        ] {
            if !v.is_empty() {
                q.push(" AND l.").push(key).push("=").push_bind(v);
            }
        }
        if let Some(range) = &f.amount {
            search::amount(&mut q, range);
        }
        if let Some((at, id)) = f.cursor {
            // The pair alone cannot use the index, so the time is given apart too.
            q.push(" AND l.created_at<=")
                .push_bind(at)
                .push(" AND (l.created_at,l.id)<(")
                .push_bind(at)
                .push(",")
                .push_bind(id)
                .push(")");
        }
        if let Some(name) = &f.person {
            search::person(&mut q, name);
        }
        q.push(" ORDER BY l.created_at DESC,l.id DESC LIMIT ")
            .push_bind(r.limit + 1);
        let rows = q.build().fetch_all(&self.0).await?;
        let more = rows.len() > r.limit as usize;
        let mut logs = Vec::new();
        let mut next_cursor = String::new();
        for row in rows.into_iter().take(r.limit as usize) {
            let at: chrono::NaiveDateTime = row.try_get("created_at")?;
            let id = row.try_get("id")?;
            if more && logs.len() + 1 == r.limit as usize {
                next_cursor = encode(at, id)
            }
            let optional = |k: &str| {
                row.try_get::<Option<String>, _>(k)
                    .map(|s| s.filter(|v| !v.is_empty()))
            };
            let name = |k: &str| optional(k).map(|name| name.filter(|v| !v.trim().is_empty()));
            logs.push(history_event(AuditLog {
                id,
                business_id: b,
                branch_id: row.try_get("branch_id")?,
                terminal_id: row.try_get("terminal_id")?,
                session_id: row.try_get("session_id")?,
                employee_id: row.try_get("employee_id")?,
                employee_name: match name("employee_name")? {
                    None => name("account_name")?,
                    named => named,
                },
                pos_user_id: row.try_get("pos_user_id")?,
                recorded_by_user_id: row.try_get("recorded_by_user_id")?,
                action: row.try_get("action")?,
                entity_type: row.try_get("entity_type")?,
                entity_id: row.try_get("entity_id")?,
                details: optional("details")?,
                reason: optional("reason")?,
                note: optional("note")?,
                before_state: optional("before_state")?,
                after_state: optional("after_state")?,
                corrects_id: row.try_get("corrects_id")?,
                ip_address: row.try_get("ip_address")?,
                created_at: at.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            }));
        }
        Ok(ListAuditResponse {
            logs,
            next_cursor,
            scope: visibility.name().into(),
            applied_filters: applied,
        })
    }

    /// The Register entry a slip is printed for, found by the till's own id
    /// at its location, and whether the print time is before the entry was
    /// made (ten minutes are allowed for clocks that differ between tills).
    pub async fn slip_entry(
        &self,
        b: i64,
        location: i64,
        key: &str,
        printed: chrono::DateTime<chrono::Utc>,
    ) -> sqlx::Result<Option<(i64, bool)>> {
        let row = sqlx::query(
            "SELECT id, CAST(COALESCE(occurred_at > ? + INTERVAL 10 MINUTE, 0) AS SIGNED) early
             FROM pos_cash_movements WHERE business_id=? AND branch_id=? AND client_entry_id=?",
        )
        .bind(printed)
        .bind(b)
        .bind(location)
        .bind(key)
        .fetch_optional(&self.0)
        .await?;
        row.map(|row| Ok((row.try_get("id")?, row.try_get::<i64, _>("early")? != 0)))
            .transpose()
    }
    /// Writes the entry's "slip printed" line unless it is already written.
    /// Returns whether this call wrote it.
    pub async fn slip_printed(
        &self,
        b: i64,
        entry: i64,
        (employee, roster, device): (i64, Option<i64>, i64),
        printed: &str,
    ) -> sqlx::Result<bool> {
        let key = format!("{}:{entry}", crate::slip::ACTION);
        // The unique history key decides the first print in one statement: a
        // second print, even at the same moment, is ignored and affects no
        // row. ON DUPLICATE KEY UPDATE would not tell them apart, because the
        // driver counts a found duplicate as an affected row. Merging into {}
        // drops the fields the entry's line did not have.
        let written = sqlx::query(
            "INSERT IGNORE INTO pos_audit_log(business_id,branch_id,terminal_id,session_id,employee_id,pos_user_id,recorded_by_user_id,
                action,entity_type,entity_id,details,reason,note,before_state,after_state,history_key)
             SELECT m.business_id,m.branch_id,m.terminal_id,m.session_id,?,?,?,?,'register_entry',m.id,'{}','','',NULL,
                JSON_MERGE_PATCH('{}',JSON_OBJECT('type',JSON_EXTRACT(r.after_state,'$.type'),'amount',JSON_EXTRACT(r.after_state,'$.amount'),
                    'currency',JSON_EXTRACT(r.after_state,'$.currency'),'supplier_name',JSON_EXTRACT(r.after_state,'$.supplier_name'),
                    'client_entry_id',m.client_entry_id,'printed_at',?)),?
             FROM pos_cash_movements m
             LEFT JOIN pos_audit_log r ON r.business_id=m.business_id AND r.history_key=CONCAT('register.entry.recorded:',m.id)
             WHERE m.business_id=? AND m.id=?",
        )
        .bind(employee)
        .bind(roster)
        .bind(device)
        .bind(crate::slip::ACTION)
        .bind(printed)
        .bind(&key)
        .bind(b)
        .bind(entry)
        .execute(&self.0)
        .await?;
        Ok(written.rows_affected() > 0)
    }
}
