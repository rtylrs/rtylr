use async_trait::async_trait;
use sqlx::MySqlPool;

use crate::application::LeadRepository;
use crate::application::{Audience, SubscriberStore};
use crate::domain::{LeadInput, SubscriberInput};
use onion_platform::email::{ContactError, Mailer};

#[derive(Clone)]
pub struct SqlxLeadRepository {
    pool: MySqlPool,
}

impl SqlxLeadRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl Audience for Mailer {
    async fn subscribe(&self, audience: &str, email: &str) -> Result<String, ContactError> {
        self.add_contact(audience, email).await
    }
}

#[async_trait]
impl SubscriberStore for SqlxLeadRepository {
    async fn pending(&self, attempts: i32, limit: i32) -> Result<Vec<(i64, String)>, String> {
        sqlx::query_as("SELECT id,email FROM voxire_newsletter_subscribers WHERE resend_synced_at IS NULL AND resend_sync_attempts < ? ORDER BY id LIMIT ?")
            .bind(attempts).bind(limit).fetch_all(&self.pool).await.map_err(|e| e.to_string())
    }
    async fn synced(&self, id: i64, contact: &str) -> Result<(), String> {
        sqlx::query("UPDATE voxire_newsletter_subscribers SET resend_contact_id = ?, resend_synced_at = CURRENT_TIMESTAMP, resend_sync_error = NULL WHERE id = ?")
            .bind(optional(contact)).bind(id).execute(&self.pool).await.map_err(|e| e.to_string())?;
        Ok(())
    }
    async fn failed(&self, id: i64, reason: &str) -> Result<(), String> {
        let reason: String = reason.chars().take(255).collect();
        sqlx::query("UPDATE voxire_newsletter_subscribers SET resend_sync_attempts = resend_sync_attempts + 1, resend_sync_error = ? WHERE id = ?")
            .bind(optional(&reason)).bind(id).execute(&self.pool).await.map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn optional(value: &str) -> Option<&str> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[async_trait]
impl LeadRepository for SqlxLeadRepository {
    async fn create_lead(
        &self,
        input: &LeadInput,
        submission_key: Option<&str>,
    ) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO voxire_website_leads \
             (name, email, phone, company, service, project, budget, source, submission_key, notify_requested_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP) \
             ON DUPLICATE KEY UPDATE id = LAST_INSERT_ID(id)",
        )
        .bind(&input.name)
        .bind(&input.email)
        .bind(optional(&input.phone))
        .bind(optional(&input.company))
        .bind(optional(&input.service))
        .bind(optional(&input.project))
        .bind(optional(&input.budget))
        .bind(optional(&input.source))
        .bind(submission_key)
        .execute(&self.pool)
        .await
        .map_err(|error| {
            eprintln!("Failed to insert website lead: {error}");
            error.to_string()
        })?;
        Ok(result.last_insert_id() as i64)
    }

    async fn create_subscriber(&self, input: &SubscriberInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO voxire_newsletter_subscribers \
             (email, source, post_slug, post_title, post_category, language) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.email)
        .bind(&input.source)
        .bind(optional(&input.post_slug))
        .bind(optional(&input.post_title))
        .bind(optional(&input.post_category))
        .bind(&input.language)
        .execute(&self.pool)
        .await
        .map_err(|error| {
            eprintln!("Failed to insert newsletter subscriber: {error}");
            error.to_string()
        })?;
        Ok(result.last_insert_id() as i64)
    }
}
