//! CRM customer capture from platform contact facts.

use chrono::NaiveDateTime;
use onion_platform::eventbus::{Event, EventSubscriber};
use sqlx::MySqlPool;
use std::sync::Arc;

#[derive(serde::Deserialize, Default)]
struct ContactCaptured {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    phone: String,
    #[serde(default)]
    total_spent: f64,
    #[serde(default)]
    count_visit: bool,
    #[serde(default)]
    marketing_opt_in: bool,
}

fn split_captured_name(name: &str, email: &str, phone: &str) -> (String, String) {
    let name = if name.is_empty() {
        if !email.is_empty() {
            email.split('@').next().unwrap_or_default().to_string()
        } else if !phone.is_empty() {
            phone.to_string()
        } else {
            "Customer".to_string()
        }
    } else {
        name.to_string()
    };
    let parts: Vec<&str> = name.split_whitespace().collect();
    match parts.as_slice() {
        [] => ("Customer".to_string(), String::new()),
        [only] => ((*only).to_string(), String::new()),
        [first, rest @ ..] => ((*first).to_string(), rest.join(" ")),
    }
}

/// Captures a contact into the customer directory once per event. The
/// capture-event row and optional customer link outbox row commit together.
pub async fn capture_contact_from_event(pool: &MySqlPool, event: &Event) -> Result<(), String> {
    if event.id == 0
        || event.business_id <= 0
        || event.subject_type.is_empty()
        || event.subject_id <= 0
    {
        return Err(
            "customer contact event requires positive event, business, and subject ids".to_string(),
        );
    }
    let contact: ContactCaptured = serde_json::from_str(&event.payload)
        .map_err(|error| format!("decode customer contact event payload: {error}"))?;
    let owner_id: i64 = sqlx::query_scalar(
        "SELECT owner_id FROM businesses WHERE id = ? AND is_active = TRUE LIMIT 1",
    )
    .bind(event.business_id)
    .fetch_optional(pool)
    .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "sql: no rows in result set".to_string())?;
    if owner_id <= 0 {
        return Err("customer contact capture resolved an invalid business owner".to_string());
    }
    capture(pool, event, &contact, owner_id).await
}

async fn capture(
    pool: &MySqlPool,
    event: &Event,
    contact: &ContactCaptured,
    owner_id: i64,
) -> Result<(), String> {
    let name = contact.name.trim();
    let email = contact.email.trim().to_lowercase();
    let phone = contact.phone.trim().to_string();
    if email.is_empty() && phone.is_empty() {
        return Ok(());
    }
    let (first_name, last_name) = split_captured_name(name, &email, &phone);
    let total_spent = format!("{:.2}", contact.total_spent);
    let visit_count: i64 = if contact.count_visit { 1 } else { 0 };
    let last_visit: Option<NaiveDateTime> =
        contact.count_visit.then(|| chrono::Utc::now().naive_utc());

    let mut tx = pool.begin().await.map_err(|error| error.to_string())?;
    let accepted = sqlx::query(
        "INSERT IGNORE INTO crm_customer_capture_events (event_id, business_id) VALUES (?, ?)",
    )
    .bind(event.id)
    .bind(event.business_id)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    if accepted.rows_affected() == 0 {
        tx.commit().await.map_err(|error| error.to_string())?;
        return Ok(());
    }

    let existing =
        onion_platform::customers::find_by_contact(&mut tx, event.business_id, &email, &phone)
            .await
            .map_err(|error| error.to_string())?;

    let last_name_value = (!last_name.is_empty()).then_some(last_name.as_str());
    let email_value = (!email.is_empty()).then_some(email.as_str());
    let phone_value = (!phone.is_empty()).then_some(phone.as_str());

    let customer_id = match existing {
        None => {
            let result = sqlx::query(
                "INSERT INTO crm_customers \
                   (owner_id, business_id, first_name, last_name, email, phone, \
                    total_spent, visit_count, last_visit_at, loyalty_tier, tags, is_active) \
                 VALUES (?, ?, ?, NULLIF(?,''), NULLIF(?,''), NULLIF(?,''), ?, ?, ?, \
                         'bronze', JSON_ARRAY(), TRUE)",
            )
            .bind(owner_id)
            .bind(event.business_id)
            .bind(&first_name)
            .bind(last_name_value)
            .bind(email_value)
            .bind(phone_value)
            .bind(&total_spent)
            .bind(visit_count)
            .bind(last_visit)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            i64::try_from(result.last_insert_id()).map_err(|error| error.to_string())?
        }
        Some(customer_id) => {
            let update_first = if name.is_empty() {
                ""
            } else {
                first_name.as_str()
            };
            let update_last = if name.is_empty() {
                None
            } else {
                last_name_value
            };
            sqlx::query(
                "UPDATE crm_customers SET \
                   first_name = CASE WHEN ? <> '' THEN ? ELSE first_name END, \
                   last_name = CASE WHEN ? <> '' THEN ? ELSE last_name END, \
                   email = CASE WHEN ? <> '' THEN ? ELSE email END, \
                   phone = CASE WHEN ? <> '' THEN ? ELSE phone END, \
                   total_spent = total_spent + ?, \
                   visit_count = visit_count + ?, \
                   last_visit_at = COALESCE(?, last_visit_at), \
                   is_active = TRUE \
                 WHERE business_id = ? AND id = ?",
            )
            .bind(update_first)
            .bind(update_first)
            .bind(update_last)
            .bind(update_last)
            .bind(email_value)
            .bind(email_value)
            .bind(phone_value)
            .bind(phone_value)
            .bind(&total_spent)
            .bind(visit_count)
            .bind(last_visit)
            .bind(event.business_id)
            .bind(customer_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| error.to_string())?;
            customer_id
        }
    };

    if contact.marketing_opt_in {
        onion_platform::customers::opt_in(&mut tx, event.business_id, customer_id)
            .await
            .map_err(|error| error.to_string())?;
    }

    let dedupe_key = format!(
        "crm_customer_linked:{}:{}:{}",
        event.subject_type, event.subject_id, customer_id
    );
    if dedupe_key.len() > 191 {
        return Err("eventbus: dedupe key exceeds 191 bytes".to_string());
    }
    if dedupe_key.len() > 187 {
        return Err("crm fact dedupe key exceeds archive capacity".to_string());
    }
    let payload = serde_json::json!({
        "source_type": event.subject_type,
        "source_id": event.subject_id,
        "customer_id": customer_id,
    })
    .to_string();
    let occurred_at = chrono::Utc::now().naive_utc();
    sqlx::query(
        "INSERT INTO crm_outbox \
           (business_id, event_type, subject_type, subject_id, payload, dedupe_key, occurred_at) \
         VALUES (?, 'crm_customer_linked', 'crm_customer', ?, ?, ?, ?) \
         ON DUPLICATE KEY UPDATE id = id",
    )
    .bind(event.business_id)
    .bind(customer_id)
    .bind(payload)
    .bind(dedupe_key)
    .bind(occurred_at)
    .execute(&mut *tx)
    .await
    .map_err(|error| error.to_string())?;
    tx.commit().await.map_err(|error| error.to_string())?;
    Ok(())
}

pub struct CustomerCaptureSubscriber {
    pool: MySqlPool,
    backplane: Arc<onion_platform::backplane::Backplane>,
}

impl CustomerCaptureSubscriber {
    pub fn new(pool: MySqlPool, backplane: Arc<onion_platform::backplane::Backplane>) -> Self {
        Self { pool, backplane }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_names_split_the_way_the_capture_repository_expects() {
        assert_eq!(
            split_captured_name("  Ada  Lovelace ", "", ""),
            ("Ada".into(), "Lovelace".into())
        );
        assert_eq!(
            split_captured_name("", "ada@example.test", ""),
            ("ada".into(), String::new())
        );
        assert_eq!(
            split_captured_name("", "", "+1 555"),
            ("+1".into(), "555".into())
        );
        assert_eq!(
            split_captured_name("   ", "", ""),
            ("Customer".into(), String::new())
        );
    }

    #[tokio::test]
    #[ignore = "requires ONION_TEST_DATABASE_URL pointing to migrated MySQL"]
    async fn only_a_ticked_box_opts_the_customer_in() -> sqlx::Result<()> {
        let pool = MySqlPool::connect(&std::env::var("ONION_TEST_DATABASE_URL").unwrap()).await?;
        let clear = "DELETE FROM crm_outbox WHERE business_id IN (8911,8912);
            DELETE FROM crm_customer_capture_events WHERE business_id IN (8911,8912);
            DELETE FROM crm_customers WHERE business_id IN (8911,8912);
            DELETE FROM businesses WHERE id IN (8911,8912);
            DELETE FROM users WHERE id=8911";
        sqlx::raw_sql(clear).execute(&pool).await?;
        sqlx::raw_sql("INSERT INTO users(id,email,password_hash) VALUES(8911,'optin@example.test','');
            INSERT INTO businesses(id,owner_id,name,slug) VALUES(8911,8911,'Opt in 8911','optin-a'),(8912,8911,'Opt in 8912','optin-b');
            INSERT INTO crm_customers(owner_id,business_id,first_name,email,consent) VALUES
                (8911,8911,'Old','old@example.test','{\"sms\":true,\"marketing\":false}'),
                (8911,8911,'Kept','kept@example.test','{\"marketing\":true}'),
                (8911,8912,'Old','old@example.test',NULL)")
            .execute(&pool).await?;
        for (id, email, ticked) in [
            (891101, "old@example.test", true),
            (891102, "kept@example.test", false),
            (891103, "new@example.test", true),
            (891104, "quiet@example.test", false),
        ] {
            let contact = onion_platform::booking_outbox::CustomerContact {
                name: "Sam",
                email,
                phone: "",
            };
            let payload = onion_platform::booking_outbox::contact_payload(&contact);
            let event = Event {
                id,
                business_id: 8911,
                event_type: "customer_contact_captured".into(),
                subject_type: "booking_appointment".into(),
                subject_id: 1,
                payload: onion_platform::booking_outbox::with_opt_in(payload, ticked),
                occurred_at: chrono::Utc::now().naive_utc(),
                dedupe_key: String::new(),
            };
            capture_contact_from_event(&pool, &event).await.unwrap();
        }
        let agreed: Vec<(i64, String, bool, bool)> = sqlx::query_as(
            "SELECT business_id,email,COALESCE(consent->'$.marketing'=TRUE,FALSE),COALESCE(consent->'$.sms'=TRUE,FALSE)
            FROM crm_customers WHERE business_id IN (8911,8912) ORDER BY id",
        )
        .fetch_all(&pool)
        .await?;
        assert_eq!(
            agreed,
            [
                (8911, "old@example.test".to_string(), true, true),
                (8911, "kept@example.test".into(), true, false),
                (8912, "old@example.test".into(), false, false),
                (8911, "new@example.test".into(), true, false),
                (8911, "quiet@example.test".into(), false, false),
            ]
        );
        sqlx::raw_sql(clear).execute(&pool).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl EventSubscriber for CustomerCaptureSubscriber {
    async fn dispatch_event(&self, event: &Event) -> Result<(), String> {
        if event.event_type != "customer_contact_captured" {
            return Ok(());
        }
        capture_contact_from_event(&self.pool, event).await?;
        self.backplane
            .invalidate(&[
                format!("cache:customer:{}:*", event.business_id),
                format!("crm:dashboard:{}|domain=v2", event.business_id),
            ])
            .await;
        Ok(())
    }
}
