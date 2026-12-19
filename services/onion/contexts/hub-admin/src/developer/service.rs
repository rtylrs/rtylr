use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;

use onion_platform::backplane::Backplane;
use onion_platform::tenant::TenantResolver;

use crate::developer::domain::{
    ApiKeyRecord, DeveloperError, WebhookDeliveryRecord, WebhookRecord,
};
use crate::developer::repo::DeveloperRepository;
use crate::security_crypto::{random_hex, secret_hash};

const API_KEY_PREFIX: &str = "rtylr_api_k1_";
const MAX_NAME_LENGTH: usize = 100;
const MAX_WEBHOOK_URL_LENGTH: usize = 2048;

const ALLOWED_SCOPES: &[&str] = &[
    "upload",
    "flow:read",
    "flow:write",
    "crm:read",
    "crm:write",
    "finance:read",
    "finance:write",
    "erp:read",
    "erp:write",
];

const SUPPORTED_EVENTS: &[&str] = &[
    "order_created",
    "menu.profile.published",
    "menu.order.created",
    "menu.table.action_requested",
    "menu.loyalty.stamp_earned",
];

#[derive(Clone)]
pub struct DeveloperService {
    pub repo: DeveloperRepository,
    pub backplane: Arc<Backplane>,
    pub tenant: Arc<dyn TenantResolver>,
}

fn ipv4_in_range(ip: Ipv4Addr, network: u32, prefix: u32) -> bool {
    let mask = if prefix == 0 {
        0
    } else {
        u32::MAX << (32 - prefix)
    };
    (u32::from(ip) & mask) == (network & mask)
}

fn internal_ipv4(ip: Ipv4Addr) -> bool {
    if ip.is_loopback()
        || ip.is_private()
        || ip.is_unspecified()
        || ip.is_link_local()
        || ip.is_multicast()
    {
        return true;
    }
    ipv4_in_range(ip, u32::from(Ipv4Addr::new(0, 0, 0, 0)), 8)
        || ipv4_in_range(ip, u32::from(Ipv4Addr::new(100, 64, 0, 0)), 10)
        || ipv4_in_range(ip, u32::from(Ipv4Addr::new(192, 0, 0, 0)), 24)
        || ipv4_in_range(ip, u32::from(Ipv4Addr::new(198, 18, 0, 0)), 15)
        || ipv4_in_range(ip, u32::from(Ipv4Addr::new(240, 0, 0, 0)), 4)
}

fn internal_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        if internal_ipv4(mapped) {
            return true;
        }
    }
    let segments = ip.segments();
    if ip == Ipv6Addr::LOCALHOST
        || ip == Ipv6Addr::UNSPECIFIED
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xff00) == 0xff00
    {
        return true;
    }
    if segments[0] == 0x2001 && segments[1] == 0x0db8 {
        return true;
    }
    false
}

fn is_internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(value) => internal_ipv4(value),
        IpAddr::V6(value) => internal_ipv6(value),
    }
}

fn is_internal_host(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    let lower = lower.strip_suffix('.').unwrap_or(&lower);
    if lower == "localhost" || lower.ends_with(".localhost") {
        return true;
    }
    let candidate = host.trim_matches(|character| character == '[' || character == ']');
    if let Ok(ip) = candidate.parse::<IpAddr>() {
        return is_internal_ip(ip);
    }
    false
}

fn authority_has_userinfo(raw_url: &str) -> bool {
    let Some((_, rest)) = raw_url.split_once("://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.contains('@')
}

fn validate_registration(
    raw_url: &str,
    events: &[String],
) -> Result<(String, Vec<String>), DeveloperError> {
    let raw_url = raw_url.trim();
    if raw_url.is_empty() {
        return Err(DeveloperError::InvalidWebhook("url is required".into()));
    }
    if raw_url.len() > MAX_WEBHOOK_URL_LENGTH {
        return Err(DeveloperError::InvalidWebhook(format!(
            "url is longer than {MAX_WEBHOOK_URL_LENGTH} characters"
        )));
    }
    let parsed = url::Url::parse(raw_url)
        .map_err(|_| DeveloperError::InvalidWebhook("url is not a valid url".into()))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(DeveloperError::InvalidWebhook(
            "url must start with http:// or https://".into(),
        ));
    }
    let host = parsed.host_str().unwrap_or("");
    if host.is_empty() {
        return Err(DeveloperError::InvalidWebhook("url has no host".into()));
    }
    if authority_has_userinfo(raw_url)
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(DeveloperError::InvalidWebhook(
            "url must not contain credentials".into(),
        ));
    }
    if is_internal_host(host) {
        return Err(DeveloperError::InvalidWebhook(
            "url must point to a public host".into(),
        ));
    }
    let mut cleaned = Vec::with_capacity(events.len());
    for event in events {
        let event = event.trim();
        if !SUPPORTED_EVENTS.contains(&event) {
            return Err(DeveloperError::InvalidWebhook(format!(
                "unsupported event {event:?}"
            )));
        }
        if !cleaned.iter().any(|existing| existing == event) {
            cleaned.push(event.to_string());
        }
    }
    Ok((raw_url.to_string(), cleaned))
}

impl DeveloperService {
    pub fn new(
        repo: DeveloperRepository,
        backplane: Arc<Backplane>,
        tenant: Arc<dyn TenantResolver>,
    ) -> Self {
        Self {
            repo,
            backplane,
            tenant,
        }
    }

    async fn invalidate_api_keys(&self, business_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:api_keys:{business_id}:*")])
            .await;
    }

    async fn invalidate_webhooks(&self, business_id: i64) {
        self.backplane
            .invalidate(&[format!("cache:webhooks:{business_id}:*")])
            .await;
    }

    pub async fn list_api_keys(&self, business_id: i64) -> Result<Vec<ApiKeyRecord>, String> {
        self.repo.list_api_keys(business_id).await
    }

    pub async fn create_api_key(
        &self,
        owner_id: i64,
        business_id: i64,
        name: &str,
        scopes: &[String],
    ) -> Result<(i64, String), DeveloperError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME_LENGTH {
            return Err(DeveloperError::InvalidApiKey(format!(
                "name is required and at most {MAX_NAME_LENGTH} characters"
            )));
        }
        for scope in scopes {
            if !ALLOWED_SCOPES.contains(&scope.as_str()) {
                return Err(DeveloperError::InvalidApiKey(format!(
                    "unsupported scope {scope:?}"
                )));
            }
        }
        let plaintext = format!("{API_KEY_PREFIX}{}", random_hex(32));
        let hash = secret_hash(&plaintext);
        let prefix: String = plaintext.chars().take(16).collect();
        let id = self
            .repo
            .create_api_key(owner_id, business_id, name, &hash, &prefix, scopes)
            .await
            .map_err(DeveloperError::Other)?;
        self.invalidate_api_keys(business_id).await;
        Ok((id, plaintext))
    }

    pub async fn revoke_api_key(
        &self,
        business_id: i64,
        key_id: i64,
    ) -> Result<(), DeveloperError> {
        if key_id == 0 {
            return Err(DeveloperError::Other("key id is required".into()));
        }
        self.repo.revoke_api_key(business_id, key_id).await?;
        self.invalidate_api_keys(business_id).await;
        Ok(())
    }

    pub async fn list_webhooks(&self, business_id: i64) -> Result<Vec<WebhookRecord>, String> {
        self.repo.list_webhooks(business_id).await
    }

    pub async fn create_webhook(
        &self,
        owner_id: i64,
        business_id: i64,
        url: &str,
        events: &[String],
    ) -> Result<(i64, String), DeveloperError> {
        let (url, events) = validate_registration(url, events)?;
        let secret = random_hex(32);
        let id = self
            .repo
            .create_webhook(owner_id, business_id, &url, &events, &secret)
            .await
            .map_err(DeveloperError::Other)?;
        self.invalidate_webhooks(business_id).await;
        Ok((id, secret))
    }

    pub async fn update_webhook(
        &self,
        business_id: i64,
        webhook_id: i64,
        url: &str,
        events: &[String],
        is_active: bool,
    ) -> Result<WebhookRecord, DeveloperError> {
        if webhook_id == 0 {
            return Err(DeveloperError::Other("webhook id is required".into()));
        }
        let (url, events) = validate_registration(url, events)?;
        self.repo
            .update_webhook(business_id, webhook_id, &url, &events, is_active)
            .await?;
        self.invalidate_webhooks(business_id).await;
        self.repo
            .get_webhook(business_id, webhook_id)
            .await?
            .ok_or_else(|| DeveloperError::Other("webhook not found".into()))
    }

    pub async fn delete_webhook(
        &self,
        business_id: i64,
        webhook_id: i64,
    ) -> Result<(), DeveloperError> {
        if webhook_id == 0 {
            return Err(DeveloperError::Other("webhook id is required".into()));
        }
        self.repo.delete_webhook(business_id, webhook_id).await?;
        self.invalidate_webhooks(business_id).await;
        Ok(())
    }

    pub async fn rotate_webhook_secret(
        &self,
        business_id: i64,
        webhook_id: i64,
    ) -> Result<String, DeveloperError> {
        if webhook_id <= 0 {
            return Err(DeveloperError::Other("webhook id is required".into()));
        }
        let secret = random_hex(32);
        self.repo
            .rotate_webhook_secret(business_id, webhook_id, &secret)
            .await?;
        self.invalidate_webhooks(business_id).await;
        Ok(secret)
    }

    pub async fn list_deliveries(
        &self,
        business_id: i64,
        webhook_id: i64,
        status: &str,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WebhookDeliveryRecord>, i64), String> {
        self.repo
            .list_deliveries(business_id, webhook_id, status, limit, offset)
            .await
    }
}

pub fn resolve_delivery_pagination(page: i32, limit: i32) -> (i32, i32, i64) {
    let page = if page < 1 { 1 } else { page };
    let limit = if limit <= 0 {
        50
    } else if limit > 200 {
        200
    } else {
        limit
    };
    let mut offset = i64::from(page - 1) * i64::from(limit);
    if offset > i64::from(i32::MAX) {
        offset = i64::from(i32::MAX);
    }
    (page, limit, offset)
}
