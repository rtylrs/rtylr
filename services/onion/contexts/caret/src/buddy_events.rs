use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::buddy_enabled;

const SUPPORT_TICKET_CREATED: &str = "support_ticket_created";
const SUPPORT_CUSTOMER_MESSAGE_CREATED: &str = "support_customer_message_created";

pub async fn enqueue_event(pool: &MySqlPool, event_id: u64, business_id: i64) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    let buddy = sqlx::query(
        "SELECT CAST(id AS SIGNED), CAST(enabled AS SIGNED), CAST(daily_run_cap AS SIGNED) \
         FROM caret_buddies WHERE business_id = ? FOR UPDATE",
    )
    .bind(business_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(buddy) = buddy else {
        return Ok(());
    };
    let buddy_id: i64 = buddy.try_get(0)?;
    let enabled: i64 = buddy.try_get(1)?;
    let daily_run_cap: i64 = buddy.try_get(2)?;
    if enabled == 0 {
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
        "SELECT CAST(COUNT(*) AS SIGNED) FROM caret_buddy_runs \
         WHERE buddy_id = ? AND trigger_kind = 'event' AND status = 'queued'",
    )
    .bind(buddy_id)
    .fetch_one(&mut *tx)
    .await?;
    let runs: i64 = sqlx::query_scalar(
        "SELECT CAST(COUNT(*) AS SIGNED) FROM caret_buddy_runs \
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
        if !buddy_enabled() {
            return Ok(());
        }
        if !matches!(
            event.event_type.as_str(),
            SUPPORT_TICKET_CREATED | SUPPORT_CUSTOMER_MESSAGE_CREATED
        ) {
            return Ok(());
        }
        enqueue_event(&self.pool, event.id, event.business_id)
            .await
            .map_err(|error| error.to_string())
    }
}
