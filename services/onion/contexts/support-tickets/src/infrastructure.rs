use async_trait::async_trait;
use chrono::{NaiveDateTime, Utc};
use onion_platform::booking_outbox::{contact_dedupe_key, contact_payload, CustomerContact};
use sqlx::mysql::{MySqlPool, MySqlRow, MySqlTransaction};
use sqlx::Row;

use crate::application::TicketRepository;
use crate::domain::{Message, MessageInput, Ticket, TicketError, TicketInput, TicketUpdateInput};

const TICKET_COLUMNS: &str = "CAST(id AS SIGNED), CAST(business_id AS SIGNED), customer_name, \
    customer_email, subject, status, priority, assigned_to, channel, \
    CAST(created_at AS DATETIME), CAST(updated_at AS DATETIME)";

#[derive(Clone)]
pub struct SqlxTicketRepository {
    pool: MySqlPool,
}

impl SqlxTicketRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

fn ticket_from_row(row: &MySqlRow) -> Result<Ticket, TicketError> {
    Ok(Ticket {
        id: row
            .try_get::<i64, _>(0)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        business_id: row
            .try_get::<i64, _>(1)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        customer_name: row
            .try_get::<String, _>(2)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        customer_email: row
            .try_get::<String, _>(3)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        subject: row
            .try_get::<String, _>(4)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        status: row
            .try_get::<Option<String>, _>(5)
            .map_err(|e| TicketError::Other(e.to_string()))?
            .unwrap_or_default(),
        priority: row
            .try_get::<Option<String>, _>(6)
            .map_err(|e| TicketError::Other(e.to_string()))?
            .unwrap_or_default(),
        assigned_to: row
            .try_get::<Option<i64>, _>(7)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        channel: row
            .try_get::<Option<String>, _>(8)
            .map_err(|e| TicketError::Other(e.to_string()))?
            .unwrap_or_default(),
        created_at: row
            .try_get::<Option<NaiveDateTime>, _>(9)
            .map_err(|e| TicketError::Other(e.to_string()))?,
        updated_at: row
            .try_get::<Option<NaiveDateTime>, _>(10)
            .map_err(|e| TicketError::Other(e.to_string()))?,
    })
}

fn optional_text(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

async fn insert_support_fact(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    event_type: &str,
    subject_type: &str,
    subject_id: i64,
    payload: &str,
    dedupe_key: String,
) -> Result<(), TicketError> {
    if business_id <= 0 || event_type.is_empty() || subject_type.is_empty() || subject_id <= 0 {
        return Err(TicketError::Other(format!(
            "eventbus: incomplete fact \"{event_type}\""
        )));
    }
    if dedupe_key.len() > 191 {
        return Err(TicketError::Other(
            "eventbus: dedupe key exceeds 191 bytes".to_string(),
        ));
    }
    if dedupe_key.len() > 183 {
        return Err(TicketError::Other(
            "support fact dedupe key exceeds archive capacity".to_string(),
        ));
    }
    let occurred_at = Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO support_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(business_id)
    .bind(event_type)
    .bind(subject_type)
    .bind(subject_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut **tx)
    .await
    .map_err(|error| TicketError::Other(error.to_string()))?;
    Ok(())
}

async fn upsert_support_customer(
    tx: &mut MySqlTransaction<'_>,
    business_id: i64,
    name: &str,
    email: &str,
) -> Result<(), TicketError> {
    let email = email.trim().to_lowercase();
    let email_value = if email.is_empty() {
        None
    } else {
        Some(email.as_str())
    };
    let existing = sqlx::query(
        "SELECT id FROM support_customers \
         WHERE business_id = ? AND email = ? \
         ORDER BY id ASC LIMIT 1",
    )
    .bind(business_id)
    .bind(email_value)
    .fetch_optional(&mut **tx)
    .await
    .map_err(|error| TicketError::Other(error.to_string()))?;
    match existing {
        None => {
            sqlx::query(
                "INSERT INTO support_customers (business_id, name, email, total_tickets, last_ticket_at) \
                 VALUES (?, ?, ?, 1, NOW())",
            )
            .bind(business_id)
            .bind(name)
            .bind(email_value)
            .execute(&mut **tx)
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        }
        Some(row) => {
            let id = row
                .try_get::<i64, _>(0)
                .map_err(|e| TicketError::Other(e.to_string()))?;
            sqlx::query(
                "UPDATE support_customers \
                 SET name = CASE WHEN ? <> '' THEN ? ELSE name END, \
                     email = CASE WHEN ? <> '' THEN ? ELSE email END, \
                     total_tickets = total_tickets + 1, \
                     last_ticket_at = NOW() \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(name)
            .bind(name)
            .bind(&email)
            .bind(email_value)
            .bind(business_id)
            .bind(id)
            .execute(&mut **tx)
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        }
    }
    Ok(())
}

#[async_trait]
impl TicketRepository for SqlxTicketRepository {
    async fn list(
        &self,
        business_id: i64,
        status: &str,
        page: i32,
        page_size: i32,
    ) -> Result<(Vec<Ticket>, i64), TicketError> {
        let page = if page < 1 { 1 } else { page };
        let page_size = if !(1..=100).contains(&page_size) {
            20
        } else {
            page_size
        };
        let offset = i64::from(page - 1) * i64::from(page_size);
        let filter = if status.is_empty() {
            ""
        } else {
            " AND status = ?"
        };
        let count = format!("SELECT COUNT(*) FROM support_tickets WHERE business_id = ?{filter}");
        let list = format!(
            "SELECT {TICKET_COLUMNS} FROM support_tickets WHERE business_id = ?{filter} \
             ORDER BY created_at DESC, id DESC LIMIT ? OFFSET ?"
        );
        let mut count =
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count.as_str())).bind(business_id);
        let mut list = sqlx::query(sqlx::AssertSqlSafe(list.as_str())).bind(business_id);
        if !status.is_empty() {
            count = count.bind(status);
            list = list.bind(status);
        }
        let (total, rows) = tokio::try_join!(
            count.fetch_one(&self.pool),
            list.bind(i64::from(page_size))
                .bind(offset)
                .fetch_all(&self.pool)
        )
        .map_err(|error| TicketError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in &rows {
            items.push(ticket_from_row(row)?);
        }
        Ok((items, total))
    }

    async fn get_by_id(&self, business_id: i64, id: i64) -> Result<Ticket, TicketError> {
        let query = format!(
            "SELECT {TICKET_COLUMNS} FROM support_tickets WHERE business_id = ? AND id = ?"
        );
        let row = sqlx::query(sqlx::AssertSqlSafe(query.as_str()))
            .bind(business_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        match row {
            Some(row) => ticket_from_row(&row),
            None => Err(TicketError::NotFound),
        }
    }

    async fn create(&self, input: &TicketInput) -> Result<i64, TicketError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        upsert_support_customer(
            &mut tx,
            input.business_id,
            &input.customer_name,
            &input.customer_email,
        )
        .await?;
        let status = optional_text(&input.status);
        let priority = optional_text(&input.priority);
        let channel = optional_text(&input.channel);
        let result = sqlx::query(
            "INSERT INTO support_tickets \
               (business_id, customer_name, customer_email, subject, status, priority, assigned_to, channel) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(input.business_id)
        .bind(&input.customer_name)
        .bind(&input.customer_email)
        .bind(&input.subject)
        .bind(status)
        .bind(priority)
        .bind(input.assigned_to)
        .bind(channel)
        .execute(&mut *tx)
        .await
        .map_err(|error| TicketError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        let contact = CustomerContact {
            name: &input.customer_name,
            email: &input.customer_email,
            phone: "",
        };
        let payload = contact_payload(&contact);
        let dedupe_key = contact_dedupe_key("support_ticket", id, &payload);
        insert_support_fact(
            &mut tx,
            input.business_id,
            "customer_contact_captured",
            "support_ticket",
            id,
            &payload,
            dedupe_key,
        )
        .await?;
        insert_support_fact(
            &mut tx,
            input.business_id,
            "support_ticket_created",
            "support_ticket",
            id,
            "{}",
            format!("support_ticket_created:support_ticket:{id}"),
        )
        .await?;
        tx.commit()
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        Ok(id)
    }

    async fn update(&self, input: &TicketUpdateInput) -> Result<(), TicketError> {
        sqlx::query(
            "UPDATE support_tickets SET \
                 subject = CASE WHEN ? <> '' THEN ? ELSE subject END, \
                 status = COALESCE(?, status), \
                 priority = COALESCE(?, priority), \
                 assigned_to = COALESCE(?, assigned_to), \
                 channel = COALESCE(?, channel) \
             WHERE business_id = ? AND id = ?",
        )
        .bind(&input.subject)
        .bind(&input.subject)
        .bind(optional_text(&input.status))
        .bind(optional_text(&input.priority))
        .bind(input.assigned_to)
        .bind(optional_text(&input.channel))
        .bind(input.business_id)
        .bind(input.id)
        .execute(&self.pool)
        .await
        .map_err(|error| TicketError::Other(error.to_string()))?;
        Ok(())
    }

    async fn list_messages(
        &self,
        business_id: i64,
        ticket_id: i64,
    ) -> Result<Vec<Message>, TicketError> {
        let rows = sqlx::query(
            "SELECT m.id, m.ticket_id, m.sender_type, m.sender_name, m.body, \
                    CAST(m.is_internal AS SIGNED), CAST(m.created_at AS DATETIME) AS created_at \
             FROM support_messages m \
             JOIN support_tickets t ON t.id = m.ticket_id \
             WHERE m.ticket_id = ? AND t.business_id = ? \
             ORDER BY m.created_at ASC",
        )
        .bind(ticket_id)
        .bind(business_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|error| TicketError::Other(error.to_string()))?;
        let mut items = Vec::with_capacity(rows.len());
        for row in rows {
            items.push(Message {
                id: row
                    .try_get::<i64, _>(0)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
                ticket_id: row
                    .try_get::<i64, _>(1)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
                sender_type: row
                    .try_get::<String, _>(2)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
                sender_name: row
                    .try_get::<String, _>(3)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
                body: row
                    .try_get::<String, _>(4)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
                is_internal: row
                    .try_get::<Option<i64>, _>(5)
                    .map_err(|e| TicketError::Other(e.to_string()))?
                    .map(|value| value != 0)
                    .unwrap_or(false),
                created_at: row
                    .try_get::<Option<NaiveDateTime>, _>(6)
                    .map_err(|e| TicketError::Other(e.to_string()))?,
            });
        }
        Ok(items)
    }

    async fn create_message(&self, input: &MessageInput) -> Result<i64, TicketError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        let business_row = sqlx::query("SELECT business_id FROM support_tickets WHERE id = ?")
            .bind(input.ticket_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        let Some(business_row) = business_row else {
            return Err(TicketError::Other("sql: no rows in result set".to_string()));
        };
        let business_id = business_row
            .try_get::<i64, _>(0)
            .map_err(|e| TicketError::Other(e.to_string()))?;
        let result = sqlx::query(
            "INSERT INTO support_messages (ticket_id, sender_type, sender_name, body, is_internal) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(input.ticket_id)
        .bind(&input.sender_type)
        .bind(&input.sender_name)
        .bind(&input.body)
        .bind(input.is_internal)
        .execute(&mut *tx)
        .await
        .map_err(|error| TicketError::Other(error.to_string()))?;
        let id = result.last_insert_id() as i64;
        if input.sender_type == "customer" && !input.is_internal {
            let payload = format!("{{\"ticket_id\":{}}}", input.ticket_id);
            insert_support_fact(
                &mut tx,
                business_id,
                "support_customer_message_created",
                "support_message",
                id,
                &payload,
                format!("support_customer_message_created:support_message:{id}"),
            )
            .await?;
        }
        tx.commit()
            .await
            .map_err(|error| TicketError::Other(error.to_string()))?;
        Ok(id)
    }
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires ONION_TEST_DATABASE_URL with migrated MySQL tables"]
async fn stored_tickets_can_be_listed_and_opened() -> sqlx::Result<()> {
    const BUSINESS: i64 = 8_205;
    let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
    let clear = || {
        sqlx::query("DELETE FROM support_tickets WHERE business_id IN (?, 8206)")
            .bind(BUSINESS)
            .execute(&pool)
    };
    clear().await?;
    for (business, subject, status, at) in [
        (BUSINESS, "old", "open", "2026-01-01"),
        (BUSINESS, "tied first", "closed", "2026-01-02"),
        (BUSINESS, "tied second", "open", "2026-01-02"),
        (8_206, "foreign", "open", "2026-01-03"),
    ] {
        sqlx::query(
            "INSERT INTO support_tickets \
               (business_id, customer_name, customer_email, subject, status, created_at) \
             VALUES (?, 'A', 'a@example.invalid', ?, ?, ?)",
        )
        .bind(business)
        .bind(subject)
        .bind(status)
        .bind(at)
        .execute(&pool)
        .await?;
    }
    let repository = SqlxTicketRepository::new(pool.clone());
    for (status, page, size, total, expected) in [
        ("", 1, 20, 3, vec!["tied second", "tied first", "old"]),
        ("", 2, 1, 3, vec!["tied first"]),
        ("open", 1, 20, 2, vec!["tied second", "old"]),
        ("pending", 1, 20, 0, vec![]),
    ] {
        let (tickets, count) = repository.list(BUSINESS, status, page, size).await.unwrap();
        let subjects: Vec<_> = tickets.iter().map(|t| t.subject.as_str()).collect();
        assert_eq!((count, subjects), (total, expected), "{status:?} {page}");
    }
    let (tickets, _) = repository.list(BUSINESS, "", 1, 20).await.unwrap();
    let ticket = repository.get_by_id(BUSINESS, tickets[2].id).await.unwrap();
    assert_eq!(ticket.created_at, tickets[2].created_at);
    assert!(ticket.created_at.is_some() && ticket.updated_at.is_some());
    assert!(matches!(
        repository.get_by_id(8_206, ticket.id).await,
        Err(TicketError::NotFound)
    ));
    clear().await?;
    Ok(())
}
