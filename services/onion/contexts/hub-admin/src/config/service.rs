use std::net::IpAddr;
use std::sync::Arc;

use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;
use subtle::ConstantTimeEq;

use crate::config::dns;
use crate::config::domain::{ConfigError, ConfigInput, ConfigRecord, CustomDomain, DomainError};
use crate::config::repo::ConfigRepository;
use crate::email;
use crate::security_crypto::random_hex;

#[derive(Clone)]
pub struct ConfigService {
    pub repo: ConfigRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}

impl ConfigService {
    pub fn new(
        repo: ConfigRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
        }
    }

    pub async fn get_config(&self, business_id: i64) -> Result<ConfigRecord, ConfigError> {
        if let Some(config) = self
            .repo
            .get_config(business_id)
            .await
            .map_err(ConfigError::Other)?
        {
            return Ok(config);
        }
        let seed = ConfigInput::seed(business_id.to_string());
        self.repo
            .create_config(&seed)
            .await
            .map_err(ConfigError::Other)?;
        self.repo
            .get_config(business_id)
            .await
            .map_err(ConfigError::Other)?
            .ok_or(ConfigError::NotFound)
    }

    pub async fn create_config(&self, input: ConfigInput) -> Result<(), ConfigError> {
        self.repo
            .create_config(&input)
            .await
            .map_err(ConfigError::Other)
    }

    pub async fn update_config(
        &self,
        business_id: i64,
        mut input: ConfigInput,
    ) -> Result<(), ConfigError> {
        input.owner_id = business_id.to_string();
        self.repo
            .update_config(&input)
            .await
            .map_err(ConfigError::Other)?;
        self.backplane
            .invalidate(&[format!("cache:business:{business_id}:*")])
            .await;
        Ok(())
    }

    pub async fn enqueue_test_email(
        &self,
        to: &str,
        from: &str,
        reply_to: &str,
    ) -> Result<(), ConfigError> {
        email::enqueue_test_email(
            &self.repo.pool,
            to,
            "Email settings test",
            "<p>Your tenant email settings are working.</p>",
            from,
            reply_to,
        )
        .await
        .map_err(ConfigError::Other)
    }

    pub async fn get_custom_domain(
        &self,
        business_id: i64,
    ) -> Result<Option<CustomDomain>, DomainError> {
        self.repo.get_custom_domain(business_id).await
    }

    async fn forget_hosts(&self, domains: &[&str]) {
        let mut patterns = Vec::new();
        for domain in domains {
            if !domain.is_empty() {
                patterns.push(format!("cache:menu:host:{domain}"));
            }
        }
        if !patterns.is_empty() {
            self.backplane.invalidate(&patterns).await;
        }
    }

    pub async fn register_custom_domain(
        &self,
        owner_id: i64,
        business_id: i64,
        raw_domain: &str,
    ) -> Result<CustomDomain, DomainError> {
        let domain_name = normalize_domain(raw_domain);
        validate_domain(&domain_name)?;
        if let Some(holder) = self.repo.get_verified_by_domain(&domain_name).await? {
            if holder.business_id != business_id {
                return Err(DomainError::Conflict);
            }
        }
        let mut previous_domain = String::new();
        if let Some(current) = self.repo.get_custom_domain(business_id).await? {
            if current.domain == domain_name && current.status == "verified" {
                return Ok(current);
            }
            previous_domain = current.domain;
        }
        let token = random_hex(24);
        let registered = self
            .repo
            .register_domain(owner_id, business_id, &domain_name, &token)
            .await?;
        self.forget_hosts(&[&previous_domain, &domain_name]).await;
        Ok(registered)
    }

    pub async fn verify_custom_domain(
        &self,
        business_id: i64,
        token: &str,
    ) -> Result<CustomDomain, DomainError> {
        let current = self
            .repo
            .get_custom_domain(business_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let trimmed_token = token.trim();
        if trimmed_token.is_empty()
            || !bool::from(
                trimmed_token
                    .as_bytes()
                    .ct_eq(current.verification_token.as_bytes()),
            )
        {
            return Err(DomainError::InvalidToken);
        }
        if current.status == "verified" {
            return Ok(current);
        }
        if let Some(holder) = self.repo.get_verified_by_domain(&current.domain).await? {
            if holder.business_id != business_id {
                return Err(DomainError::Conflict);
            }
        }
        if !dns::challenge_matches(&current.domain, &current.verification_token).await {
            return Err(DomainError::DnsVerificationFailed);
        }
        self.repo
            .verify_domain(business_id, &current.verification_token)
            .await?;
        self.forget_hosts(&[&current.domain]).await;
        self.repo
            .get_custom_domain(business_id)
            .await?
            .ok_or(DomainError::NotFound)
    }

    pub async fn remove_custom_domain(&self, business_id: i64) -> Result<(), DomainError> {
        let current = self.repo.get_custom_domain(business_id).await?;
        let domain = current.map(|item| item.domain).unwrap_or_default();
        self.repo.remove_domain(business_id).await?;
        self.forget_hosts(&[&domain]).await;
        Ok(())
    }
}

fn normalize_domain(raw: &str) -> String {
    let lower = raw.trim().to_lowercase();
    lower.strip_suffix('.').unwrap_or(&lower).to_string()
}

fn validate_domain(value: &str) -> Result<(), DomainError> {
    if value.is_empty() || value.len() > 253 || value.parse::<IpAddr>().is_ok() {
        return Err(DomainError::InvalidDomain);
    }
    for suffix in ["rtylr.com", "tryrtylr.com", "voxire.com", "voxire.dev"] {
        if value == suffix || value.ends_with(&format!(".{suffix}")) {
            return Err(DomainError::InvalidDomain);
        }
    }
    let labels: Vec<&str> = value.split('.').collect();
    if labels.len() < 2 {
        return Err(DomainError::InvalidDomain);
    }
    for label in labels {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return Err(DomainError::InvalidDomain);
        }
        if !label.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        }) {
            return Err(DomainError::InvalidDomain);
        }
    }
    Ok(())
}
