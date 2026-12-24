pub mod flags;
pub mod people;

use crate::domain::{encode, history_event, Filter};
use sqlx::{MySqlPool, QueryBuilder, Row};
use voxie_contracts::contracts::pos::audit::v1::types::{AuditLog, ListAuditResponse};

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
    pub async fn page(&self, b: i64, f: Filter, scope: &str) -> sqlx::Result<ListAuditResponse> {
        let r = f.req;
        // What stock cost is for the people who read the whole History, not for a cashier who reads
        // their own lines.
        let state = |column: &str| {
            if scope == "own" {
                format!("CAST(JSON_REMOVE(l.{column},'$.cost','$.cost_currency') AS CHAR) {column}")
            } else {
                format!("CAST(l.{column} AS CHAR) {column}")
            }
        };
        let (details, before, after) = (
            state("details"),
            state("before_state"),
            state("after_state"),
        );
        let mut q=QueryBuilder::new(format!("SELECT l.id,l.business_id,l.branch_id,l.terminal_id,l.session_id,l.employee_id,l.pos_user_id,l.recorded_by_user_id,
            l.action,l.entity_type,l.entity_id,{details},l.reason,l.note,{before},
            {after},l.corrects_id,l.ip_address,CAST(l.created_at AS DATETIME) AS created_at,pu.name employee_name FROM pos_audit_log l
            LEFT JOIN pos_users pu ON pu.business_id=l.business_id AND pu.user_id=l.employee_id AND pu.location_id=l.branch_id WHERE l.business_id="));
        q.push_bind(b)
            .push(" AND l.created_at>=")
            .push_bind(f.from)
            .push(" AND l.created_at<")
            .push_bind(f.to);
        for (key, id) in [
            ("branch_id", r.location_id),
            ("terminal_id", r.terminal_id),
            ("employee_id", r.employee_id),
        ] {
            if id > 0 {
                q.push(" AND l.").push(key).push("=").push_bind(id);
            }
        }
        if scope == "own" {
            // Flags are for the reviewers, and would tell a cashier where the limits are.
            q.push(" AND l.action<>").push_bind(flags::FLAGGED);
        }
        if !r.group.trim().is_empty() {
            q.push(" AND l.action LIKE ")
                .push_bind(format!("{}.%", r.group.trim()));
        }
        for (key, v) in [
            ("action", r.action.trim()),
            ("entity_type", r.entity_type.trim()),
        ] {
            if !v.is_empty() {
                q.push(" AND l.").push(key).push("=").push_bind(v);
            }
        }
        if let Some((at, id)) = f.cursor {
            q.push(" AND (l.created_at,l.id)<(")
                .push_bind(at)
                .push(",")
                .push_bind(id)
                .push(")");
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
            logs.push(history_event(AuditLog {
                id,
                business_id: b,
                branch_id: row.try_get("branch_id")?,
                terminal_id: row.try_get("terminal_id")?,
                session_id: row.try_get("session_id")?,
                employee_id: row.try_get("employee_id")?,
                employee_name: row.try_get("employee_name")?,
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
            scope: scope.into(),
        })
    }
}
