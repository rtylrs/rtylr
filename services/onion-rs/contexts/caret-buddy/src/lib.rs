//! Caret buddy event queue and due-routine scheduler.

use onion_platform::config::env_trimmed;
use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::{MySqlPool, Row};

pub const JOB_NAME: &str = "caret.buddy_schedule";
pub const SCHEDULE_ENV: &str = "CARET_BUDDY_SCHEDULE";
pub const DEFAULT_SCHEDULE: &str = "* * * * *";
pub const ENABLED_ENV: &str = "CARET_BUDDY_ENABLED";

fn enabled_value(raw: &str) -> bool {
    !matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "0" | "f" | "false" | "no" | "off"
    )
}

/// The kill switch for buddy event handling and scheduling.
pub fn enabled() -> bool {
    enabled_value(&env_trimmed(ENABLED_ENV))
}

pub async fn enqueue_event(pool: &MySqlPool, event_id: u64, business_id: i64) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    let buddy = sqlx::query(
        "SELECT id, enabled, daily_run_cap FROM caret_buddies \
         WHERE business_id = ? FOR UPDATE",
    )
    .bind(business_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(buddy) = buddy else {
        return Ok(());
    };
    let buddy_id: i64 = buddy.try_get("id")?;
    let enabled: bool = buddy
        .try_get::<Option<bool>, _>("enabled")?
        .unwrap_or(false);
    let daily_run_cap: i64 = buddy.try_get("daily_run_cap")?;
    if !enabled {
        return Ok(());
    }
    let inserted =
        sqlx::query("INSERT IGNORE INTO caret_buddy_events (event_id, buddy_id) VALUES (?, ?)")
            .bind(event_id)
            .bind(buddy_id)
            .execute(&mut *tx)
            .await?;
    if inserted.rows_affected() == 0 {
        tx.commit().await?;
        return Ok(());
    }
    let queued: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM caret_buddy_runs \
         WHERE buddy_id = ? AND trigger_kind = 'event' AND status = 'queued'",
    )
    .bind(buddy_id)
    .fetch_one(&mut *tx)
    .await?;
    let runs: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM caret_buddy_runs \
         WHERE buddy_id = ? AND created_at >= DATE_SUB(NOW(), INTERVAL 24 HOUR)",
    )
    .bind(buddy_id)
    .fetch_one(&mut *tx)
    .await?;
    if queued == 0 && runs < daily_run_cap {
        sqlx::query(
            "INSERT INTO caret_buddy_runs (buddy_id, business_id, trigger_kind) \
             VALUES (?, ?, 'event')",
        )
        .bind(buddy_id)
        .bind(business_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

/// Queues one run for every routine whose time has come and moves its next
/// run forward. A buddy over its daily cap advances without queueing.
pub async fn enqueue_due(pool: &MySqlPool, limit: i64) -> sqlx::Result<usize> {
    let mut tx = pool.begin().await?;
    let due = sqlx::query(
        "SELECT id, buddy_id, business_id, every_minutes FROM caret_buddy_routines \
         WHERE enabled = 1 AND next_run_at IS NOT NULL AND next_run_at <= NOW() \
         ORDER BY next_run_at LIMIT ? FOR UPDATE",
    )
    .bind(limit)
    .fetch_all(&mut *tx)
    .await?;
    let mut queued = 0usize;
    for routine in due {
        let routine_id: i64 = routine.try_get("id")?;
        let buddy_id: i64 = routine.try_get("buddy_id")?;
        let daily_run_cap: i64 =
            sqlx::query_scalar("SELECT daily_run_cap FROM caret_buddies WHERE id = ?")
                .bind(buddy_id)
                .fetch_one(&mut *tx)
                .await?;
        let runs: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM caret_buddy_runs \
             WHERE buddy_id = ? AND created_at >= DATE_SUB(NOW(), INTERVAL 24 HOUR)",
        )
        .bind(buddy_id)
        .fetch_one(&mut *tx)
        .await?;
        if runs < daily_run_cap {
            let business_id: i64 = routine.try_get("business_id")?;
            sqlx::query(
                "INSERT INTO caret_buddy_runs \
                   (buddy_id, business_id, routine_id, trigger_kind) \
                 VALUES (?, ?, ?, 'routine')",
            )
            .bind(buddy_id)
            .bind(business_id)
            .bind(routine_id)
            .execute(&mut *tx)
            .await?;
            queued += 1;
        }
        sqlx::query(
            "UPDATE caret_buddy_routines \
             SET last_run_at = NOW(), \
                 next_run_at = DATE_ADD(next_run_at, INTERVAL \
                   (FLOOR(TIMESTAMPDIFF(MINUTE, next_run_at, NOW()) / every_minutes) + 1) \
                   * every_minutes MINUTE) \
             WHERE id = ?",
        )
        .bind(routine_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(queued)
}

pub struct BuddyEvents {
    pool: MySqlPool,
}

impl BuddyEvents {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl EventSubscriber for BuddyEvents {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if !enabled() {
            return Ok(());
        }
        if !matches!(
            event.event_type.as_str(),
            "support_ticket_created" | "support_customer_message_created"
        ) {
            return Ok(());
        }
        enqueue_event(&self.pool, event.id, event.business_id)
            .await
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::enabled_value;

    #[test]
    fn kill_switch_matches_go_false_words() {
        for raw in ["0", "f", "false", "FALSE", "no", "off", " Off "] {
            assert!(!enabled_value(raw), "{raw} should disable");
        }
        for raw in ["", "1", "true", "yes", "on", "anything"] {
            assert!(enabled_value(raw), "{raw} should enable");
        }
    }
}
