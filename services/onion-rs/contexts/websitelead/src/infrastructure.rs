use async_trait::async_trait;
use sqlx::MySqlPool;

use crate::application::LeadRepository;
use crate::domain::{LeadInput, SubscriberInput};

#[derive(Clone)]
pub struct SqlxLeadRepository {
    pool: MySqlPool,
}

impl SqlxLeadRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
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
    async fn create_lead(&self, input: &LeadInput) -> Result<i64, String> {
        let result = sqlx::query(
            "INSERT INTO voxire_website_leads \
             (name, email, phone, company, service, project, budget, source) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.name)
        .bind(&input.email)
        .bind(optional(&input.phone))
        .bind(optional(&input.company))
        .bind(optional(&input.service))
        .bind(optional(&input.project))
        .bind(optional(&input.budget))
        .bind(optional(&input.source))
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
