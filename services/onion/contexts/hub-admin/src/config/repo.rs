use sqlx::mysql::MySqlPool;
use sqlx::Row;

use crate::config::domain::{
    is_duplicate_error, ConfigInput, ConfigRecord, CustomDomain, DomainError,
};
use crate::security_crypto::secret_hash;

fn parse_meta_tags(raw: Option<String>) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default()
}

fn map_config_row(row: &sqlx::mysql::MySqlRow) -> ConfigRecord {
    ConfigRecord {
        owner_id: row.get::<i64, _>(0).to_string(),
        business_id: row.get(1),
        site_name: row.get::<Option<String>, _>(2).unwrap_or_default(),
        logo_url: row.get::<Option<String>, _>(3).unwrap_or_default(),
        favicon_url: row.get::<Option<String>, _>(4).unwrap_or_default(),
        meta_tags: parse_meta_tags(row.get(5)),
        contact_email: row.get::<Option<String>, _>(6).unwrap_or_default(),
        contact_number: row.get::<Option<String>, _>(7).unwrap_or_default(),
        sender_email: row.get::<Option<String>, _>(8).unwrap_or_default(),
        email_provider: row.get::<Option<String>, _>(9).unwrap_or_default(),
        sender_name: row.get::<Option<String>, _>(10).unwrap_or_default(),
        reply_to_email: row.get::<Option<String>, _>(11).unwrap_or_default(),
        email_notifications_enabled: row.get::<Option<i64>, _>(12).unwrap_or(0) != 0,
        smtp_host: row.get::<Option<String>, _>(13).unwrap_or_default(),
        smtp_port: row.get::<Option<i64>, _>(14).unwrap_or(0) as i32,
        smtp_username: row.get::<Option<String>, _>(15).unwrap_or_default(),
        smtp_password_configured: row
            .get::<Option<String>, _>(16)
            .is_some_and(|value| !value.is_empty()),
        website: row.get::<Option<String>, _>(17).unwrap_or_default(),
        maps_url: row.get::<Option<String>, _>(18).unwrap_or_default(),
        address: row.get::<Option<String>, _>(19).unwrap_or_default(),
        city: row.get::<Option<String>, _>(20).unwrap_or_default(),
        zipcode: row.get::<Option<String>, _>(21).unwrap_or_default(),
        country: row.get::<Option<String>, _>(22).unwrap_or_default(),
        instagram: row.get::<Option<String>, _>(23).unwrap_or_default(),
        maintenance_mode: row.get::<Option<i64>, _>(24).unwrap_or(0) != 0,
        maintenance_notice: row.get::<Option<String>, _>(25).unwrap_or_default(),
        addons_enabled: row.get::<Option<i64>, _>(26).unwrap_or(0) != 0,
        enable_reviews: row.get::<Option<i64>, _>(27).unwrap_or(0) != 0,
        enable_wishlist: row.get::<Option<i64>, _>(28).unwrap_or(0) != 0,
        enable_newsletter_signup: row.get::<Option<i64>, _>(29).unwrap_or(0) != 0,
        about_content: row.get::<Option<String>, _>(30).unwrap_or_default(),
        footer_sub_text: row.get::<Option<String>, _>(31).unwrap_or_default(),
        business_slug: String::new(),
        business_name: String::new(),
    }
}

fn map_domain_row(row: &sqlx::mysql::MySqlRow) -> CustomDomain {
    CustomDomain {
        id: row.get(0),
        owner_id: row.get(1),
        business_id: row.get(2),
        domain: row.get(3),
        status: row.get(4),
        verification_token: row.get(5),
        ssl_status: row.get(6),
        verified_at: row.get(7),
        created_at: row.get(8),
        updated_at: row.get(9),
    }
}

fn nonempty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

#[derive(Clone)]
pub struct ConfigRepository {
    pub pool: MySqlPool,
}

impl ConfigRepository {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    pub async fn get_config(&self, business_id: i64) -> Result<Option<ConfigRecord>, String> {
        let row = sqlx::query(
            "SELECT CAST(owner_id AS SIGNED), business_id, site_name, logo_url, favicon_url, \
                    CAST(meta_tags AS CHAR), contact_email, contact_number, sender_email, \
                    email_provider, sender_name, reply_to_email, \
                    CAST(email_notifications_enabled AS SIGNED), smtp_host, \
                    CAST(smtp_port AS SIGNED), smtp_username, smtp_password_hash, website, \
                    maps_url, address, city, zipcode, country, instagram, \
                    CAST(maintenance_mode AS SIGNED), maintenance_notice, \
                    CAST(addons_enabled AS SIGNED), CAST(enable_reviews AS SIGNED), \
                    CAST(enable_wishlist AS SIGNED), CAST(enable_newsletter_signup AS SIGNED), \
                    about_content, footer_sub_text \
             FROM config WHERE business_id = ?",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        let Some(row) = row else {
            return Ok(None);
        };
        let mut record = map_config_row(&row);
        let business = sqlx::query_as::<_, (Option<String>, String)>(
            "SELECT slug, name FROM businesses WHERE id = ? ORDER BY id ASC LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await;
        if let Ok(Some((slug, name))) = business {
            record.business_slug = slug.unwrap_or_default();
            record.business_name = name;
        }
        Ok(Some(record))
    }

    pub async fn create_config(&self, input: &ConfigInput) -> Result<(), String> {
        let owner_id = input
            .owner_id
            .parse::<i64>()
            .map_err(|_| "invalid owner id".to_string())?;
        let meta_tags =
            serde_json::to_string(&input.meta_tags).map_err(|error| error.to_string())?;
        let email_provider = if input.email_provider.is_empty() {
            "resend".to_string()
        } else {
            input.email_provider.clone()
        };
        let result = sqlx::query(
            "INSERT INTO config (owner_id, business_id, site_name, logo_url, favicon_url, \
                meta_tags, contact_email, contact_number, sender_email, email_provider, \
                sender_name, reply_to_email, email_notifications_enabled, smtp_host, smtp_port, \
                smtp_username, smtp_password_hash, website, maps_url, address, city, zipcode, \
                country, instagram, maintenance_mode, maintenance_notice, addons_enabled, \
                enable_reviews, enable_wishlist, enable_newsletter_signup, about_content, \
                footer_sub_text) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, \
                ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(owner_id)
        .bind(owner_id)
        .bind(nonempty(&input.site_name))
        .bind(nonempty(&input.logo_url))
        .bind(nonempty(&input.favicon_url))
        .bind(meta_tags)
        .bind(&input.contact_email)
        .bind(&input.contact_number)
        .bind(nonempty(&input.sender_email))
        .bind(email_provider)
        .bind(nonempty(&input.sender_name))
        .bind(nonempty(&input.reply_to_email))
        .bind(input.email_notifications_enabled)
        .bind(nonempty(&input.smtp_host))
        .bind(if input.smtp_port > 0 {
            Some(input.smtp_port)
        } else {
            None
        })
        .bind(nonempty(&input.smtp_username))
        .bind(Option::<String>::None)
        .bind(nonempty(&input.website))
        .bind(nonempty(&input.maps_url))
        .bind(nonempty(&input.address))
        .bind(nonempty(&input.city))
        .bind(nonempty(&input.zipcode))
        .bind(nonempty(&input.country))
        .bind(nonempty(&input.instagram))
        .bind(input.maintenance_mode)
        .bind(nonempty(&input.maintenance_notice))
        .bind(input.addons_enabled)
        .bind(input.enable_reviews)
        .bind(input.enable_wishlist)
        .bind(input.enable_newsletter_signup)
        .bind(&input.about_content)
        .bind(nonempty(&input.footer_sub_text))
        .execute(&self.pool)
        .await;
        match result {
            Ok(_) => Ok(()),
            Err(error) if is_duplicate_error(&error) => Ok(()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub async fn update_config(&self, input: &ConfigInput) -> Result<(), String> {
        let business_id = input
            .owner_id
            .parse::<i64>()
            .map_err(|_| "invalid owner id".to_string())?;
        let meta_tags =
            serde_json::to_string(&input.meta_tags).map_err(|error| error.to_string())?;
        let email_provider = if input.email_provider.is_empty() {
            "resend".to_string()
        } else {
            input.email_provider.clone()
        };
        sqlx::query(
            "UPDATE config SET site_name = ?, logo_url = ?, favicon_url = ?, meta_tags = ?, \
                contact_email = ?, contact_number = ?, sender_email = ?, email_provider = ?, \
                sender_name = ?, reply_to_email = ?, email_notifications_enabled = ?, \
                smtp_host = ?, smtp_port = ?, smtp_username = ?, website = ?, maps_url = ?, \
                address = ?, city = ?, zipcode = ?, country = ?, instagram = ?, \
                maintenance_mode = ?, maintenance_notice = ?, addons_enabled = ?, \
                enable_reviews = ?, enable_wishlist = ?, enable_newsletter_signup = ?, \
                about_content = ?, footer_sub_text = ? \
             WHERE business_id = ?",
        )
        .bind(nonempty(&input.site_name))
        .bind(nonempty(&input.logo_url))
        .bind(nonempty(&input.favicon_url))
        .bind(meta_tags)
        .bind(&input.contact_email)
        .bind(&input.contact_number)
        .bind(nonempty(&input.sender_email))
        .bind(email_provider)
        .bind(nonempty(&input.sender_name))
        .bind(nonempty(&input.reply_to_email))
        .bind(input.email_notifications_enabled)
        .bind(nonempty(&input.smtp_host))
        .bind(if input.smtp_port > 0 {
            Some(input.smtp_port)
        } else {
            None
        })
        .bind(nonempty(&input.smtp_username))
        .bind(nonempty(&input.website))
        .bind(nonempty(&input.maps_url))
        .bind(nonempty(&input.address))
        .bind(nonempty(&input.city))
        .bind(nonempty(&input.zipcode))
        .bind(nonempty(&input.country))
        .bind(nonempty(&input.instagram))
        .bind(input.maintenance_mode)
        .bind(nonempty(&input.maintenance_notice))
        .bind(input.addons_enabled)
        .bind(input.enable_reviews)
        .bind(input.enable_wishlist)
        .bind(input.enable_newsletter_signup)
        .bind(&input.about_content)
        .bind(nonempty(&input.footer_sub_text))
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| error.to_string())?;
        if !input.smtp_password.is_empty() {
            sqlx::query("UPDATE config SET smtp_password_hash = ? WHERE business_id = ?")
                .bind(secret_hash(&input.smtp_password))
                .bind(business_id)
                .execute(&self.pool)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub async fn get_custom_domain(
        &self,
        business_id: i64,
    ) -> Result<Option<CustomDomain>, DomainError> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, domain, status, verification_token, \
                    ssl_status, CAST(verified_at AS DATETIME) AS verified_at, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM custom_domains WHERE business_id = ? LIMIT 1",
        )
        .bind(business_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| DomainError::Other(error.to_string()))?;
        Ok(row.as_ref().map(map_domain_row))
    }

    pub async fn get_verified_by_domain(
        &self,
        domain: &str,
    ) -> Result<Option<CustomDomain>, DomainError> {
        let row = sqlx::query(
            "SELECT id, owner_id, business_id, domain, status, verification_token, \
                    ssl_status, CAST(verified_at AS DATETIME) AS verified_at, CAST(created_at AS DATETIME) AS created_at, CAST(updated_at AS DATETIME) AS updated_at \
             FROM custom_domains WHERE domain = ? AND status = 'verified' LIMIT 1",
        )
        .bind(domain)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| DomainError::Other(error.to_string()))?;
        Ok(row.as_ref().map(map_domain_row))
    }

    pub async fn register_domain(
        &self,
        owner_id: i64,
        business_id: i64,
        domain: &str,
        token: &str,
    ) -> Result<CustomDomain, DomainError> {
        let current = self.get_custom_domain(business_id).await?;
        let result = match current {
            Some(current) if current.domain == domain => {
                sqlx::query(
                    "UPDATE custom_domains SET verification_token = ?, \
                        status = 'pending_verification', ssl_status = 'pending', verified_at = NULL \
                     WHERE business_id = ? AND domain = ?",
                )
                .bind(token)
                .bind(business_id)
                .bind(domain)
                .execute(&self.pool)
                .await
            }
            Some(_) => {
                sqlx::query(
                    "UPDATE custom_domains SET owner_id = ?, domain = ?, verification_token = ?, \
                        status = 'pending_verification', ssl_status = 'pending', verified_at = NULL \
                     WHERE business_id = ?",
                )
                .bind(owner_id)
                .bind(domain)
                .bind(token)
                .bind(business_id)
                .execute(&self.pool)
                .await
            }
            None => {
                sqlx::query(
                    "INSERT INTO custom_domains (owner_id, business_id, domain, verification_token) \
                     VALUES (?, ?, ?, ?)",
                )
                .bind(owner_id)
                .bind(business_id)
                .bind(domain)
                .bind(token)
                .execute(&self.pool)
                .await
            }
        };
        match result {
            Ok(_) => {}
            Err(error) if is_duplicate_error(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::Other(error.to_string())),
        }
        self.get_custom_domain(business_id)
            .await?
            .ok_or(DomainError::NotFound)
    }

    pub async fn verify_domain(&self, business_id: i64, token: &str) -> Result<(), DomainError> {
        let current = self
            .get_custom_domain(business_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let result = sqlx::query(
            "UPDATE custom_domains SET status = 'verified', ssl_status = 'pending', \
                verified_at = CURRENT_TIMESTAMP \
             WHERE business_id = ? AND verification_token = ?",
        )
        .bind(business_id)
        .bind(token)
        .execute(&self.pool)
        .await;
        match result {
            Ok(result) => {
                if result.rows_affected() == 0 {
                    return Err(DomainError::InvalidToken);
                }
            }
            Err(error) if is_duplicate_error(&error) => return Err(DomainError::Conflict),
            Err(error) => return Err(DomainError::Other(error.to_string())),
        }
        sqlx::query(
            "DELETE FROM custom_domains WHERE domain = ? AND business_id <> ? AND status <> 'verified'",
        )
        .bind(&current.domain)
        .bind(business_id)
        .execute(&self.pool)
        .await
        .map_err(|error| DomainError::Other(error.to_string()))?;
        Ok(())
    }

    pub async fn remove_domain(&self, business_id: i64) -> Result<(), DomainError> {
        sqlx::query("DELETE FROM custom_domains WHERE business_id = ?")
            .bind(business_id)
            .execute(&self.pool)
            .await
            .map_err(|error| DomainError::Other(error.to_string()))?;
        Ok(())
    }
}
