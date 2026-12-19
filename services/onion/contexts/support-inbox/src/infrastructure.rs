use async_trait::async_trait;
use chrono::NaiveDateTime;
use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::application::InboxRepository;
use crate::domain::InboxItem;

#[derive(Clone)]
pub struct SqlxInboxRepository {
    pool: MySqlPool,
}

impl SqlxInboxRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl InboxRepository for SqlxInboxRepository {
    async fn list(
        &self,
        business_id: i64,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<InboxItem>, i64), String> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = i64::from(page - 1) * i64::from(page_size);
        let total_row = sqlx::query(
            "SELECT COUNT(*) FROM support_tickets \
             WHERE business_id = ? AND status IN ('open','pending')",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let total = total_row.try_get::<i64, _>(0).map_err(|e| e.to_string())?;
        let rows = sqlx::query(
            "SELECT t.id, t.customer_name, t.customer_email, t.subject, t.status, t.priority, \
                    t.channel, last_message.body AS last_message, \
                    CAST(last_message.created_at AS DATETIME) AS last_message_at, \
                    COALESCE(message_stats.message_count, 0) AS message_count \
             FROM ( \
                 SELECT id, customer_name, customer_email, subject, status, priority, channel, CAST(updated_at AS DATETIME) AS updated_at \
                 FROM support_tickets tickets \
                 WHERE tickets.business_id = ? AND tickets.status IN ('open','pending') \
                 ORDER BY updated_at DESC, id DESC \
                 LIMIT ? OFFSET ? \
             ) AS t \
             LEFT JOIN ( \
                 SELECT m.ticket_id, MAX(m.created_at) AS last_message_at, COUNT(*) AS message_count \
                 FROM support_messages m \
                 INNER JOIN ( \
                     SELECT id \
                     FROM support_tickets tickets \
                     WHERE tickets.business_id = ? AND tickets.status IN ('open','pending') \
                     ORDER BY updated_at DESC, id DESC \
                     LIMIT ? OFFSET ? \
                 ) AS page_tickets ON page_tickets.id = m.ticket_id \
                 GROUP BY m.ticket_id \
             ) AS message_stats ON message_stats.ticket_id = t.id \
             LEFT JOIN support_messages last_message \
                 ON last_message.ticket_id = t.id \
                AND last_message.created_at = message_stats.last_message_at \
             LEFT JOIN support_messages newer \
                 ON newer.ticket_id = last_message.ticket_id \
                AND newer.created_at = last_message.created_at \
                AND newer.id > last_message.id \
             WHERE newer.id IS NULL \
             GROUP BY t.id, t.customer_name, t.customer_email, t.subject, t.status, t.priority, \
                      t.channel, t.updated_at, last_message.id, last_message.body, \
                      last_message.created_at, message_stats.message_count \
             ORDER BY t.updated_at DESC, t.id DESC",
        )
        .bind(business_id)
        .bind(i64::from(page_size))
        .bind(offset)
        .bind(business_id)
        .bind(i64::from(page_size))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            let message_count = row
                .try_get::<Option<i64>, _>(9)
                .map_err(|e| e.to_string())?
                .unwrap_or(0) as i32;
            items.push(InboxItem {
                ticket_id: row.try_get::<i64, _>(0).map_err(|e| e.to_string())?,
                customer_name: row.try_get::<String, _>(1).map_err(|e| e.to_string())?,
                customer_email: row.try_get::<String, _>(2).map_err(|e| e.to_string())?,
                subject: row.try_get::<String, _>(3).map_err(|e| e.to_string())?,
                status: row
                    .try_get::<Option<String>, _>(4)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                priority: row
                    .try_get::<Option<String>, _>(5)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                channel: row
                    .try_get::<Option<String>, _>(6)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                last_message: row
                    .try_get::<Option<String>, _>(7)
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default(),
                last_message_at: row
                    .try_get::<Option<NaiveDateTime>, _>(8)
                    .map_err(|e| e.to_string())?,
                message_count,
            });
        }
        Ok((items, total))
    }

    async fn unread_count(&self, business_id: i64) -> Result<i64, String> {
        let row = sqlx::query(
            "SELECT COUNT(*) FROM support_tickets WHERE business_id = ? AND status = 'open'",
        )
        .bind(business_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        row.try_get::<i64, _>(0).map_err(|e| e.to_string())
    }
}
