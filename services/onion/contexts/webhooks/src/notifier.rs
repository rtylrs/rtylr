//! Dead-delivery notices: one email per failing registration per UTC day.

use chrono::{NaiveDate, Utc};
use onion_platform::email::{
    escape,
    queue::{self, Message},
};
use sqlx::{MySqlPool, Row};

const DEAD_NOTIFY_WITHIN_HOURS: i64 = 24;
const DEAD_NOTIFY_BATCH: i64 = 100;

struct FailingRegistration {
    business_id: i64,
    webhook_id: i64,
    url: String,
    dead_count: i64,
}

fn delivery_count_phrase(count: i64) -> String {
    if count == 1 {
        "One event".to_string()
    } else {
        format!("{count} events")
    }
}

fn dead_delivery_html(registration: &FailingRegistration, name: &str) -> String {
    let greeting = if name.is_empty() {
        String::new()
    } else {
        format!("<p>Hi {},</p>", escape(name))
    };
    format!(
        "{greeting}<p>{} to your webhook endpoint <code>{}</code> could not be delivered and have been given up on.</p>\
         <p>Events are retried several times before this happens, so the endpoint has been unreachable \
         or returning errors for a while. Anything already given up on will not be sent again.</p>\
         <p>The delivery attempts, including what your endpoint answered, are available from the \
         developer settings for this business.</p>",
        escape(&delivery_count_phrase(registration.dead_count)),
        escape(&registration.url),
    )
}

fn dead_delivery_text(registration: &FailingRegistration, name: &str) -> String {
    let greeting = if name.is_empty() {
        String::new()
    } else {
        format!("Hi {name},\n\n")
    };
    format!(
        "{greeting}{} to your webhook endpoint {} could not be delivered and have been given up on.\n\n\
         Events are retried several times before this happens, so the endpoint has been unreachable \
         or returning errors for a while. Anything already given up on will not be sent again.\n\n\
         The delivery attempts, including what your endpoint answered, are available from the \
         developer settings for this business.",
        delivery_count_phrase(registration.dead_count),
        registration.url,
    )
}

async fn record_notice(
    pool: &MySqlPool,
    registration: &FailingRegistration,
    notified_on: NaiveDate,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO webhook_dead_delivery_notices (business_id, webhook_id, notice_date) \
         VALUES (?, ?, ?) \
         ON DUPLICATE KEY UPDATE notice_date = VALUES(notice_date)",
    )
    .bind(registration.business_id)
    .bind(registration.webhook_id)
    .bind(notified_on)
    .execute(pool)
    .await?;
    Ok(())
}

async fn notify_one(pool: &MySqlPool, registration: &FailingRegistration, notified_on: NaiveDate) {
    let owner = sqlx::query_scalar::<_, i64>(
        "SELECT owner_id FROM hub_webhooks WHERE id = ? AND business_id = ?",
    )
    .bind(registration.webhook_id)
    .bind(registration.business_id)
    .fetch_optional(pool)
    .await;
    let owner_id = match owner {
        Ok(Some(owner_id)) => owner_id,
        Ok(None) => {
            eprintln!(
                "webhooks: failing registration has no owner webhook_id={} business_id={} dead_deliveries={}",
                registration.webhook_id, registration.business_id, registration.dead_count
            );
            return;
        }
        Err(error) => {
            eprintln!(
                "webhooks: could not resolve webhook owner webhook_id={}: {error}",
                registration.webhook_id
            );
            return;
        }
    };
    let contact = sqlx::query(
        "SELECT u.email, COALESCE(u.full_name, '') AS full_name \
         FROM authorization_business_members member \
         JOIN users u ON u.id = member.user_id \
         WHERE member.business_id = ? AND member.user_id = ? AND member.status = 'active' \
         LIMIT 1",
    )
    .bind(registration.business_id)
    .bind(owner_id)
    .fetch_optional(pool)
    .await;
    let contact = match contact {
        Ok(contact) => contact,
        Err(error) => {
            eprintln!(
                "webhooks: could not resolve a notification recipient webhook_id={}: {error}",
                registration.webhook_id
            );
            return;
        }
    };
    let Some(contact) = contact else {
        eprintln!(
            "webhooks: failing registration owner is no longer an active member webhook_id={} user_id={}",
            registration.webhook_id, owner_id
        );
        if let Err(error) = record_notice(pool, registration, notified_on).await {
            eprintln!(
                "webhooks: could not record a dead-delivery notice webhook_id={}: {error}",
                registration.webhook_id
            );
        }
        return;
    };
    let email = contact
        .try_get::<Option<String>, _>("email")
        .ok()
        .flatten()
        .unwrap_or_default();
    let name = contact
        .try_get::<Option<String>, _>("full_name")
        .ok()
        .flatten()
        .unwrap_or_default();
    if email.is_empty() {
        eprintln!(
            "webhooks: failing registration owner has no email address webhook_id={} user_id={}",
            registration.webhook_id, owner_id
        );
        if let Err(error) = record_notice(pool, registration, notified_on).await {
            eprintln!(
                "webhooks: could not record a dead-delivery notice webhook_id={}: {error}",
                registration.webhook_id
            );
        }
        return;
    }
    let dedupe_key = format!(
        "webhook_dead:{}:{}",
        registration.webhook_id,
        notified_on.format("%Y-%m-%d")
    );
    let message = Message {
        to: email,
        subject: "A webhook endpoint has stopped receiving events".to_string(),
        html: dead_delivery_html(registration, &name),
        text: dead_delivery_text(registration, &name),
        priority: 1,
        dedupe_key,
        ..Default::default()
    };
    if let Err(error) = queue::enqueue(pool, &message).await {
        eprintln!(
            "webhooks: could not queue a dead-delivery notification webhook_id={}: {error}",
            registration.webhook_id
        );
        return;
    }
    if let Err(error) = record_notice(pool, registration, notified_on).await {
        eprintln!(
            "webhooks: could not record a dead-delivery notice webhook_id={}: {error}",
            registration.webhook_id
        );
    }
}

/// Sends at most one message per failing registration, skipping registrations
/// already told on the same UTC day.
pub async fn notify_failing(pool: &MySqlPool) -> Result<(), String> {
    let now = Utc::now();
    let notified_on = now.date_naive();
    let rows = sqlx::query(
        "SELECT d.business_id, d.webhook_id, w.url, COUNT(*) AS dead_count \
         FROM webhook_deliveries d \
         JOIN hub_webhooks w ON w.id = d.webhook_id AND w.business_id = d.business_id \
         WHERE d.status = 'dead' \
           AND d.updated_at >= DATE_SUB(NOW(), INTERVAL ? HOUR) \
           AND NOT EXISTS ( \
             SELECT 1 FROM webhook_dead_delivery_notices n \
             WHERE n.business_id = d.business_id \
               AND n.webhook_id = d.webhook_id \
               AND n.notice_date = ? \
           ) \
         GROUP BY d.business_id, d.webhook_id, w.url \
         ORDER BY d.webhook_id ASC LIMIT ?",
    )
    .bind(DEAD_NOTIFY_WITHIN_HOURS)
    .bind(notified_on)
    .bind(DEAD_NOTIFY_BATCH)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("listing failing registrations: {error}"))?;
    let mut failing = Vec::with_capacity(rows.len());
    for row in rows {
        failing.push(FailingRegistration {
            business_id: row.try_get(0).map_err(|error| error.to_string())?,
            webhook_id: row.try_get(1).map_err(|error| error.to_string())?,
            url: row.try_get(2).map_err(|error| error.to_string())?,
            dead_count: row.try_get(3).map_err(|error| error.to_string())?,
        });
    }
    for registration in &failing {
        notify_one(pool, registration, notified_on).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_phrase_reads_naturally_at_one() {
        assert_eq!(delivery_count_phrase(1), "One event");
        assert_eq!(delivery_count_phrase(4), "4 events");
    }

    #[test]
    fn message_names_the_endpoint_and_escapes_html() {
        let registration = FailingRegistration {
            business_id: 1,
            webhook_id: 2,
            url: "https://example.test/hook?a=1&b=<x>".into(),
            dead_count: 3,
        };
        assert!(dead_delivery_text(&registration, "Sam").contains("3 events"));
        assert!(dead_delivery_text(&registration, "Sam").contains(&registration.url));
        let html = dead_delivery_html(&registration, "A & B");
        assert!(html.contains("A &amp; B"));
        assert!(!html.contains("<x>"));
    }
}
