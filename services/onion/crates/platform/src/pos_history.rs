//! Writes one line of the POS History. Every line names an action the server
//! itself saw happen: no route takes an action or a line from a client.

use serde_json::Value;
use sqlx::{MySqlConnection, MySqlPool};
use std::time::Duration;

/// How far a till's clock may be off. A longer gap means the till sent late.
pub const CLOCK_TOLERANCE_SECONDS: i64 = 600;

const QUIET_LIMIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Who {
    /// Who the line is about: their own History shows it.
    pub employee: i64,
    /// Their roster row, only when their PIN proved it was them.
    pub roster: Option<i64>,
    /// The account the device was signed in with.
    pub recorder: Option<i64>,
}

impl Who {
    pub fn account(user: i64) -> Self {
        Self {
            employee: user,
            roster: None,
            recorder: Some(user),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub business: i64,
    /// Zero when the event belongs to the whole business.
    pub location: i64,
    pub terminal: Option<i64>,
    pub who: Who,
    pub action: &'static str,
    pub entity_type: &'static str,
    pub entity: Option<i64>,
    pub state: Value,
    /// Names the event: a second line with the same key is not written.
    pub key: String,
}

/// A key for an event that can happen again and has no id of its own.
pub fn new_key(action: &str) -> String {
    format!("{action}:{}", uuid::Uuid::new_v4())
}

pub async fn write(conn: &mut MySqlConnection, line: &Line) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO pos_audit_log(business_id,branch_id,terminal_id,employee_id,pos_user_id,
            recorded_by_user_id,action,entity_type,entity_id,details,after_state,history_key)
         VALUES(?,?,?,?,?,?,?,?,?,'{}',?,?) ON DUPLICATE KEY UPDATE id=id",
    )
    .bind(line.business)
    .bind(line.location)
    .bind(line.terminal)
    .bind(line.who.employee)
    .bind(line.who.roster)
    .bind(line.who.recorder)
    .bind(line.action)
    .bind(line.entity_type)
    .bind(line.entity)
    .bind(line.state.to_string())
    .bind(&line.key)
    .execute(conn)
    .await?;
    Ok(())
}

/// For events at the till that must go on whatever happens to History: a
/// failure or a slow database is logged, never returned.
pub async fn write_quietly(pool: &MySqlPool, line: &Line) {
    let written = tokio::time::timeout(QUIET_LIMIT, async {
        write(&mut *pool.acquire().await?, line).await
    })
    .await;
    let reason = match written {
        Ok(Ok(())) => return,
        Ok(Err(error)) => error.to_string(),
        Err(_) => "timed out".into(),
    };
    eprintln!(
        "POS History {} of business {} not recorded: {reason}",
        line.action, line.business
    );
}
