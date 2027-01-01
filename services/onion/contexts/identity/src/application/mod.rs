use std::sync::Arc;
use std::time::Duration;

use onion_platform::auth::{JwtHelper, TokenClaims};
use onion_platform::authorization::{
    resolve, EffectiveAccess, ProvisioningState, ProvisioningStatus, RequestBusiness,
};
use onion_platform::backplane::Backplane;
use onion_platform::config::{env_or_default, AUTH_APP_URL, DEFAULT_API_URL};
use onion_platform::tenant::membership_verified;

use crate::infrastructure::{IdentityRepository, UserAccessState, UserAuthRow};

mod auth;
mod batch;
mod oauth;

pub use oauth::{redirects_allowed, CONNECTOR_CLIENT_ID};

/// What one access check read about a request.
pub struct RequestAccess {
    pub access: EffectiveAccess,
    pub provisioning: ProvisioningStatus,
    pub business: RequestBusiness,
    membership_active: bool,
}

impl RequestAccess {
    /// The same rule as `IdentityService::resolve_business_id`.
    pub fn membership_verified(&self) -> bool {
        self.membership_active && self.business.is_active.unwrap_or(true)
    }
}

pub struct IdentityService {
    repository: IdentityRepository,
    session_jwt: JwtHelper,
    oauth_jwt: JwtHelper,
    auth_app_url: String,
    issuer: String,
    backplane: Option<Arc<Backplane>>,
}

#[async_trait::async_trait]
impl onion_platform::tenant::TenantResolver for IdentityService {
    async fn resolve_business_id(&self, b: i64, u: i64) -> Result<i64, String> {
        IdentityService::resolve_business_id(self, b, u).await
    }
}
impl IdentityService {
    pub async fn account_by_email(&self, email: &str) -> sqlx::Result<Option<i64>> {
        self.repository.account_by_email(email).await
    }
    pub fn new(
        repository: IdentityRepository,
        jwt_secret: impl Into<String>,
        jwt_duration: Duration,
    ) -> Self {
        let secret = jwt_secret.into();
        let jwt_duration = if jwt_duration.is_zero() {
            Duration::from_secs(24 * 60 * 60)
        } else {
            jwt_duration
        };
        let auth_app_url = onion_platform::config::global()
            .map(|config| config.auth_app_url.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| AUTH_APP_URL.to_string());
        Self {
            repository,
            session_jwt: JwtHelper::new(secret.clone(), "onion-platform", jwt_duration),
            oauth_jwt: JwtHelper::new(secret, "rtylr", jwt_duration),
            auth_app_url,
            issuer: env_or_default("PUBLIC_API_URL", DEFAULT_API_URL)
                .trim_end_matches('/')
                .to_string(),
            backplane: None,
        }
    }

    /// The URL OAuth clients know this server by (RFC 8414 `issuer`).
    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    pub fn with_backplane(mut self, backplane: Arc<Backplane>) -> Self {
        self.backplane = Some(backplane);
        self
    }

    pub async fn validate_token(&self, token: &str) -> Result<TokenClaims, String> {
        let mut claims = match self.session_jwt.access_token_claims(token) {
            Ok(claims) => claims,
            Err(_) => self
                .oauth_jwt
                .oauth_access_token_claims(token)
                .map_err(|_| "invalid credentials".to_string())?,
        };
        let token_epoch = claims.token_epoch;

        let (user, state) = self
            .repository
            .get_user_session_state(claims.user_id)
            .await?
            .ok_or_else(|| "invalid credentials".to_string())?;
        if claims.business_id <= 0 {
            claims.business_id = user.business_id;
        }
        claims.is_console_admin = user.is_console_admin;
        if token_epoch != user.token_epoch || !has_active_account_access(&user, &state) {
            return Err("invalid credentials".to_string());
        }
        Ok(claims)
    }

    pub async fn effective_access(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<EffectiveAccess, String> {
        self.request_access(business_id, user_id)
            .await
            .map(|request| request.access)
    }

    /// Effective access with the provisioning state and business it was checked
    /// against. Read fresh every time, so a revoked member loses access on the
    /// next request.
    pub async fn request_access(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<RequestAccess, String> {
        let business_id = if business_id > 0 {
            business_id
        } else {
            self.repository.get_user_business_id(user_id).await?
        };
        let member = self
            .repository
            .get_authorization_snapshot(business_id, user_id)
            .await?
            .filter(|member| member.provisioning.state == ProvisioningState::Active)
            .ok_or_else(|| "forbidden".to_string())?;
        Ok(RequestAccess {
            membership_active: member.snapshot.membership_active,
            access: resolve(member.snapshot),
            provisioning: member.provisioning,
            business: member.business,
        })
    }

    pub async fn provisioning_status(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<ProvisioningStatus>, String> {
        self.repository
            .get_provisioning_status(business_id, user_id)
            .await
    }

    pub async fn is_mfa_verified(&self, business_id: i64, user_id: i64) -> Result<bool, String> {
        self.repository.is_mfa_verified(business_id, user_id).await
    }

    pub async fn resolve_business_id(&self, business_id: i64, user_id: i64) -> Result<i64, String> {
        if membership_verified(business_id, user_id) {
            return Ok(business_id);
        }
        self.repository
            .resolve_business_id(business_id, user_id)
            .await
    }

    pub async fn member_contact(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<Option<(String, String)>, String> {
        match self.effective_access(business_id, user_id).await {
            Ok(_) => {}
            Err(e) if e == "forbidden" => return Ok(None),
            Err(e) => return Err(e),
        }
        Ok(self
            .repository
            .get_user_auth(user_id)
            .await?
            .map(|u| (u.full_name, u.email)))
    }
    pub async fn business_user_name(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<String, String> {
        self.repository
            .business_user_name(business_id, user_id)
            .await
    }
}

fn has_active_account_access(user: &UserAuthRow, state: &UserAccessState) -> bool {
    !user.is_banned && (user.is_console_admin || !state.has_permissions || state.has_active_access)
}
