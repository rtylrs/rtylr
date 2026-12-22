use std::sync::Arc;
use std::time::Duration;

use onion_platform::auth::{JwtHelper, TokenClaims};
use onion_platform::authorization::{
    resolve, EffectiveAccess, ProvisioningState, ProvisioningStatus,
};
use onion_platform::backplane::Backplane;
use onion_platform::config::AUTH_APP_URL;

use crate::infrastructure::IdentityRepository;

mod auth;
mod batch;
mod oauth;

pub struct IdentityService {
    repository: IdentityRepository,
    session_jwt: JwtHelper,
    oauth_jwt: JwtHelper,
    auth_app_url: String,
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
            backplane: None,
        }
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

        let user = self
            .repository
            .get_user_auth(claims.user_id)
            .await?
            .ok_or_else(|| "invalid credentials".to_string())?;
        if claims.business_id <= 0 {
            claims.business_id = user.business_id;
        }
        claims.is_console_admin = user.is_console_admin;
        if token_epoch != user.token_epoch || !self.has_active_account_access(&user).await? {
            return Err("invalid credentials".to_string());
        }
        Ok(claims)
    }

    async fn has_active_account_access(
        &self,
        user: &crate::infrastructure::UserAuthRow,
    ) -> Result<bool, String> {
        if user.is_banned {
            return Ok(false);
        }
        if user.is_console_admin {
            return Ok(true);
        }
        let Some(state) = self.repository.get_user_access_state(user.id).await? else {
            return Ok(false);
        };
        Ok(!state.has_permissions || state.has_active_access)
    }

    pub async fn effective_access(
        &self,
        business_id: i64,
        user_id: i64,
    ) -> Result<EffectiveAccess, String> {
        let business_id = if business_id > 0 {
            business_id
        } else {
            self.repository.get_user_business_id(user_id).await?
        };
        let user = self
            .repository
            .get_user_auth(user_id)
            .await?
            .ok_or_else(|| "forbidden".to_string())?;
        let _ = user;
        if !self.repository.get_business_exists(business_id).await? {
            return Err("forbidden".to_string());
        }
        let business_apps = self.repository.get_business_apps(business_id).await?;
        self.repository
            .get_business_subscription_exists(business_id)
            .await?;
        let snapshot = self
            .repository
            .get_authorization_snapshot(business_id, user_id, &business_apps)
            .await?
            .ok_or_else(|| "forbidden".to_string())?;
        let access = resolve(snapshot);
        let status = self
            .repository
            .get_provisioning_status(business_id, user_id)
            .await?;
        match status {
            Some(status) if status.state == ProvisioningState::Active => Ok(access),
            _ => Err("forbidden".to_string()),
        }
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
