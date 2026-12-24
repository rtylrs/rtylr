use std::time::Duration;

use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

use crate::authorization::{
    EffectiveAccess, ProvisioningState, ProvisioningStatus, RequestBusiness, APP_POS,
};

pub const PRODUCT_PLATFORM_HEADER: &str = "X-Product-Platform";
pub const PRODUCT_PLATFORM_RTYLR: &str = "rtylr";
pub const PRODUCT_PLATFORM_VOXIRE: &str = "voxire";
pub const PRODUCT_PLATFORM_UNKNOWN: &str = "unknown";
pub const SESSION_TOKEN_ISSUER: &str = "onion-platform";
pub const OAUTH_TOKEN_ISSUER: &str = "rtylr";

#[derive(Debug, Clone, Default)]
pub struct AuthUser {
    pub user_id: i64,
    pub business_id: i64,
    pub session_id: i64,
    pub is_console_admin: bool,
    pub platform: String,
    pub platform_user_id: i64,
    pub plan_id: i64,
    pub token: String,
    pub ip: String,
    pub oauth_client_id: String,
    pub oauth_scopes: Vec<String>,
    pub effective_access: Option<EffectiveAccess>,
    pub provisioning_status: Option<ProvisioningStatus>,
    pub business: Option<RequestBusiness>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PosLocationScope {
    BusinessWide,
    Restricted(Vec<i64>),
}

pub fn has_scoped_app_permission(
    auth_user: &AuthUser,
    app_id: &str,
    permission: &str,
    scope_type: &str,
    scope_id: &str,
) -> bool {
    if !auth_user.has_app_permission(app_id, permission) {
        return false;
    }
    let Some(access) = &auth_user.effective_access else {
        return false;
    };
    access.is_owner
        || access.is_admin
        || access.apps.iter().any(|app| {
            app.app_id == app_id
                && app.licensed
                && app.has_access
                && app.permission_scopes.get(permission).is_some_and(|scopes| {
                    scopes.is_empty()
                        || scopes
                            .iter()
                            .any(|scope| scope.scope_type == scope_type && scope.id == scope_id)
                })
        })
}
impl AuthUser {
    pub fn is_console_admin(&self) -> bool {
        self.is_console_admin
    }

    pub fn is_oauth_token(&self) -> bool {
        !self.oauth_client_id.is_empty()
    }

    pub fn has_oauth_scope(&self, required: &str) -> bool {
        let Some((app, access)) = required.split_once(':') else {
            return false;
        };
        for granted in &self.oauth_scopes {
            if granted == required {
                return true;
            }
            if access == "read" && granted == &format!("{app}:write") {
                return true;
            }
        }
        false
    }

    fn has_active_provisioning(&self) -> bool {
        match &self.provisioning_status {
            Some(status) => status.state.is_active_state(),
            None => true,
        }
    }

    pub fn is_business_admin(&self) -> bool {
        if !self.has_active_provisioning() {
            return false;
        }
        self.effective_access
            .as_ref()
            .map(|access| access.is_owner || access.is_admin)
            .unwrap_or(false)
    }

    pub fn has_dashboard_permission(&self, permission: &str) -> bool {
        if !self.has_active_provisioning() {
            return false;
        }
        let Some(access) = &self.effective_access else {
            return false;
        };
        if access.is_owner || access.is_admin {
            return true;
        }
        access
            .dash_permissions
            .iter()
            .any(|granted| granted == permission)
    }

    pub fn has_app_access(&self, app_id: &str) -> bool {
        if !self.has_active_provisioning() {
            return false;
        }
        let Some(access) = &self.effective_access else {
            return false;
        };
        access
            .apps
            .iter()
            .any(|app| app.app_id == app_id && app.licensed && app.has_access)
    }

    /// Mirrors legacy auth.HasAnyAppScope: whether the user has any resource
    /// access within an app. Scoped apps require at least one scope.
    pub fn has_any_app_scope(&self, app_id: &str) -> bool {
        if !self.has_active_provisioning() {
            return false;
        }
        let Some(access) = &self.effective_access else {
            return false;
        };
        for app in &access.apps {
            if app.app_id != app_id || !app.licensed || !app.has_access {
                continue;
            }
            if access.is_owner || access.is_admin {
                return true;
            }
            if app_id != "pos" && app_id != "flow" {
                return true;
            }
            return !app.permission_scopes.is_empty();
        }
        false
    }

    pub fn has_app_permission(&self, app_id: &str, permission: &str) -> bool {
        if !self.has_active_provisioning() {
            return false;
        }
        let Some(access) = &self.effective_access else {
            return false;
        };
        for app in &access.apps {
            if app.app_id == app_id
                && app.licensed
                && app.has_access
                && (access.is_owner || access.is_admin)
            {
                return true;
            }
        }
        for app in &access.apps {
            if app.app_id != app_id || !app.licensed || !app.has_access {
                continue;
            }
            if app.permissions.iter().any(|granted| granted == permission) {
                return true;
            }
        }
        false
    }

    /// Mirrors legacy auth.HasBusinessWideAppPermission: the permission must be
    /// held with no resource scope restriction, or the user is an owner/admin.
    pub fn has_business_wide_app_permission(&self, app_id: &str, permission: &str) -> bool {
        if !self.has_app_permission(app_id, permission) {
            return false;
        }
        let Some(access) = &self.effective_access else {
            return false;
        };
        if access.is_owner || access.is_admin {
            return true;
        }
        access.apps.iter().any(|app| {
            app.app_id == app_id
                && app.licensed
                && app.has_access
                && app
                    .permission_scopes
                    .get(permission)
                    .is_some_and(|scopes| scopes.is_empty())
        })
    }

    /// None means the permission is absent. An empty restricted list grants no locations.
    pub fn pos_location_scope(&self, permission: &str) -> Option<PosLocationScope> {
        if self.has_business_wide_app_permission(APP_POS, permission) {
            return Some(PosLocationScope::BusinessWide);
        }
        if !self.has_app_permission(APP_POS, permission) {
            return None;
        }
        let locations = self
            .effective_access
            .as_ref()?
            .apps
            .iter()
            .filter(|app| app.app_id == APP_POS && app.licensed && app.has_access)
            .filter_map(|app| app.permission_scopes.get(permission))
            .flatten()
            .filter(|scope| scope.scope_type == "pos_location")
            .filter_map(|scope| {
                let id = scope.id.parse::<i64>().ok()?;
                (id > 0 && id.to_string() == scope.id).then_some(id)
            })
            .collect::<Vec<_>>();
        Some(PosLocationScope::Restricted(locations))
    }

    /// Owners, admins and business-wide POS staff managers run a till at every
    /// location. Everyone else follows their Team location assignment.
    pub fn runs_every_pos_location(&self) -> bool {
        self.has_business_wide_app_permission(APP_POS, "pos:employees:manage")
    }

    pub fn provisioning_state(&self) -> Option<&ProvisioningState> {
        self.provisioning_status
            .as_ref()
            .map(|status| &status.state)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Device {
    pub user: Option<AuthUser>,
    pub language: String,
    pub is_anonymous: bool,
    pub ip: String,
    pub country: String,
    pub user_agent: String,
    pub device_info: String,
    pub platform: String,
    pub device_unique_identifier: String,
    pub platform_version: String,
    pub has_proxy_enabled: bool,
    pub tv_os_version: String,
    pub tv_device_model: String,
    pub browser: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TokenClaims {
    pub user_id: i64,
    pub business_id: i64,
    pub session_id: i64,
    pub is_console_admin: bool,
    pub platform: String,
    pub platform_user_id: i64,
    pub plan_id: i64,
    pub oauth_client_id: String,
    pub scope: String,
    pub expires_at: i64,
    pub token_epoch: i64,
}

#[derive(Debug, Clone)]
pub enum JwtError {
    InvalidToken,
    TokenExpired,
}

#[derive(Debug, Clone)]
pub struct JwtHelper {
    secret: String,
    issuer: String,
    duration: Duration,
}

impl JwtHelper {
    pub fn new(secret: impl Into<String>, issuer: impl Into<String>, duration: Duration) -> Self {
        Self {
            secret: secret.into(),
            issuer: issuer.into(),
            duration,
        }
    }

    pub fn duration(&self) -> Duration {
        self.duration
    }

    pub fn issuer(&self) -> &str {
        &self.issuer
    }

    /// Mirrors jwtutils.ValidateToken: URL path-unescape the token, accept HMAC
    /// signing methods, require issuer + expiration, and return parsed claims.
    pub fn validate_token(&self, token: &str) -> Result<serde_json::Value, JwtError> {
        if token.is_empty() {
            return Err(JwtError::InvalidToken);
        }
        let decoded = percent_decode_str(token)
            .decode_utf8()
            .map_err(|_| JwtError::InvalidToken)?;
        let header =
            jsonwebtoken::decode_header(decoded.as_ref()).map_err(|_| JwtError::InvalidToken)?;
        let algorithm = match header.alg {
            Algorithm::HS256 => Algorithm::HS256,
            Algorithm::HS384 => Algorithm::HS384,
            Algorithm::HS512 => Algorithm::HS512,
            _ => return Err(JwtError::InvalidToken),
        };
        let mut validation = Validation::new(algorithm);
        validation.leeway = 0;
        validation.set_issuer(&[self.issuer.as_str()]);
        validation.set_required_spec_claims(&["exp"]);
        validation.validate_exp = true;
        validation.validate_aud = false;

        let data = jsonwebtoken::decode::<serde_json::Value>(
            decoded.as_ref(),
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &validation,
        )
        .map_err(|error| match error.kind() {
            jsonwebtoken::errors::ErrorKind::ExpiredSignature => JwtError::TokenExpired,
            _ => JwtError::InvalidToken,
        })?;
        Ok(data.claims)
    }

    pub fn access_token_claims(&self, token: &str) -> Result<TokenClaims, JwtError> {
        let value = self.validate_token(token)?;
        token_claims_from_value(&value)
    }

    pub fn oauth_access_token_claims(&self, token: &str) -> Result<TokenClaims, JwtError> {
        let value = self.validate_token(token)?;
        let mut claims = token_claims_from_value(&value)?;
        if claims.oauth_client_id.is_empty() {
            claims.oauth_client_id = OAUTH_TOKEN_ISSUER.to_string();
        }
        Ok(claims)
    }

    pub fn secret(&self) -> &str {
        &self.secret
    }
}

fn parse_flexible_i64(value: Option<&serde_json::Value>, field: &str) -> Result<i64, JwtError> {
    match value {
        None | Some(serde_json::Value::Null) => Ok(0),
        Some(serde_json::Value::Number(number)) => number.as_i64().ok_or_else(|| {
            let _ = field;
            JwtError::InvalidToken
        }),
        Some(serde_json::Value::String(text)) => text.parse::<i64>().map_err(|_| {
            let _ = field;
            JwtError::InvalidToken
        }),
        _ => Err(JwtError::InvalidToken),
    }
}

fn token_claims_from_value(value: &serde_json::Value) -> Result<TokenClaims, JwtError> {
    let object = value.as_object().ok_or(JwtError::InvalidToken)?;
    let get = |key: &str| object.get(key);
    Ok(TokenClaims {
        user_id: parse_flexible_i64(get("user_id"), "user_id")?,
        business_id: parse_flexible_i64(get("business_id"), "business_id")?,
        session_id: parse_flexible_i64(get("session_id"), "session_id")?,
        is_console_admin: object
            .get("is_console_admin")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        platform: object
            .get("platform")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        platform_user_id: parse_flexible_i64(get("platform_user_id"), "platform_user_id")?,
        plan_id: parse_flexible_i64(get("plan_id"), "plan_id")?,
        oauth_client_id: object
            .get("cid")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        scope: object
            .get("scope")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        expires_at: object
            .get("exp")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0),
        token_epoch: parse_flexible_i64(get("token_epoch"), "token_epoch")?,
    })
}

pub fn resolve_product_platform(
    header_product_platform: Option<&str>,
    header_product_platform_legacy: Option<&str>,
    origin: Option<&str>,
    host: Option<&str>,
    referer: Option<&str>,
) -> String {
    if let Some(value) = header_product_platform.and_then(normalize_product_platform) {
        return value.to_string();
    }
    if let Some(value) = header_product_platform_legacy.and_then(normalize_product_platform) {
        return value.to_string();
    }
    for candidate in [origin, host, referer].into_iter().flatten() {
        if let Some(platform) = infer_product_platform(candidate) {
            return platform.to_string();
        }
    }
    PRODUCT_PLATFORM_UNKNOWN.to_string()
}

fn normalize_product_platform(raw: &str) -> Option<&'static str> {
    match raw.trim().to_lowercase().as_str() {
        PRODUCT_PLATFORM_RTYLR => Some(PRODUCT_PLATFORM_RTYLR),
        PRODUCT_PLATFORM_VOXIRE => Some(PRODUCT_PLATFORM_VOXIRE),
        _ => None,
    }
}

fn infer_product_platform(candidate: &str) -> Option<&'static str> {
    let lower = candidate.to_lowercase();
    if lower.contains("rtylr") {
        Some(PRODUCT_PLATFORM_RTYLR)
    } else if lower.contains("voxire") || lower.contains("voxelect") {
        Some(PRODUCT_PLATFORM_VOXIRE)
    } else {
        None
    }
}

#[cfg(test)]
mod pos_location_tests;
