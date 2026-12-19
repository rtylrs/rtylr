use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use onion_identity::application::IdentityService;
use onion_platform::auth::{AuthUser, PRODUCT_PLATFORM_HEADER};
use onion_platform::authorization::{
    APP_CRM, APP_ERP, APP_FINANCE, APP_FLOW, APP_HR, APP_HUB, APP_INSIGHTS, APP_MENU, APP_POS,
    APP_RECRUIT,
};
use onion_platform::feature_access::{
    alternate_feature_permissions, feature_permission_for_request,
};
use onion_platform::http::{json_response, onekit_error_response};

const BUSINESS_MISMATCH_CODE: &str = "business_mismatch";
const BUSINESS_MISMATCH_MESSAGE: &str =
    "Your active business has changed. Reload the page to continue.";

const ANONYMOUS_ROUTES: &[&str] = &[
    "/health",
    "/version",
    "/invalidate-cache",
    "/flow/ws",
    "/flow/github/webhook",
    "/quote",
    "/contact",
    "/newsletter",
    "/analytics/event",
    "/metrics",
    "/hub/subscription/v1/plans",
    "/oauth/authorize",
    "/common/auth/v1/register",
    "/common/auth/v1/login",
    "/common/auth/v1/register/google",
    "/common/auth/v1/refresh",
    "/common/auth/v1/revoke",
    "/common/auth/v1/password-reset/request",
    "/common/auth/v1/password-reset/confirm",
    "/common/auth/v1/verify-email",
    "/common/auth/v1/resend-verification",
    "/common/auth/v1/invite/accept",
    "/common/auth/v1/email-exists",
    "/common/auth/v1/google/authorize",
    "/common/oauth/v1/token",
    "/common/oauth/v1/revoke",
];

const PROVISIONING_PATHS: &[&str] = &[
    "/hub/user/v1/users/me",
    "/hub/user/v1/users/password",
    "/common/auth/v1/verify-email",
    "/common/auth/v1/resend-verification",
];

fn normalized_path(path: &str) -> String {
    path.trim_end_matches('/').to_lowercase()
}

fn is_anonymous(path: &str) -> bool {
    if ANONYMOUS_ROUTES.contains(&path) {
        return true;
    }
    let normalized = normalized_path(path);
    normalized == "/metrics"
        || normalized == "/upload"
        || normalized == "/upload/plan"
        || normalized == "/upload/responsive"
        || normalized == "/upload/variants"
        || normalized == "/capabilities"
        || normalized == "/videos/info"
        || normalized == "/purge"
        || normalized == "/sign"
        || normalized.starts_with("/files/")
        || normalized.starts_with("/images/")
}

fn is_provisioning_path(path: &str) -> bool {
    let normalized = normalized_path(path);
    PROVISIONING_PATHS.contains(&normalized.as_str())
}

fn is_mfa_path(path: &str, enrolled: bool) -> bool {
    match normalized_path(path).as_str() {
        "/hub/security/v1/state"
        | "/hub/security/v1/mfa/verify"
        | "/hub/security/v1/mfa/recovery" => true,
        "/hub/security/v1/mfa/enroll" | "/hub/security/v1/mfa/enroll/confirm" => !enrolled,
        _ => false,
    }
}

fn parse_oauth_scopes(scope: &str) -> Vec<String> {
    let mut scopes = Vec::new();
    for field in scope.split_whitespace() {
        if !scopes.iter().any(|existing| existing == field) {
            scopes.push(field.to_string());
        }
    }
    scopes
}

fn required_oauth_scope(method: &Method, path: &str) -> (String, bool) {
    let cleaned = clean_path(&path.to_lowercase());
    if cleaned == "/common/oauth/v1/me" || cleaned == "/common/oauth/v1/revoke" {
        return (String::new(), true);
    }
    let app = cleaned
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("");
    if !["flow", "crm", "finance", "erp", "pos"].contains(&app) {
        return (String::new(), false);
    }
    let access = if method == Method::GET || method == Method::HEAD || method == Method::OPTIONS {
        "read"
    } else {
        "write"
    };
    (format!("{app}:{access}"), true)
}

fn clean_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    format!("/{}", parts.join("/"))
}

fn app_for_path(path: &str) -> Option<&'static str> {
    let normalized = normalized_path(path);
    if normalized == "/pos/menu-item/v1/menu-items"
        || normalized.starts_with("/pos/menu-item/v1/menu-items/")
    {
        return Some(APP_MENU);
    }
    if normalized == "/hub/menu" || normalized.starts_with("/hub/menu/") {
        return Some(APP_MENU);
    }
    for app in [
        APP_POS,
        APP_ERP,
        APP_HR,
        APP_CRM,
        APP_FINANCE,
        APP_FLOW,
        APP_INSIGHTS,
        APP_MENU,
        APP_RECRUIT,
    ] {
        let prefix = format!("/{app}");
        if normalized == prefix || normalized.starts_with(&format!("{prefix}/")) {
            return Some(app);
        }
    }
    None
}

fn has_cross_app_read_access(method: &Method, path: &str, user: &AuthUser) -> bool {
    if *method != Method::GET {
        return false;
    }
    let normalized = normalized_path(path);
    if normalized == "/crm/customer/v1/customers" {
        if !user.has_app_access(APP_FINANCE) {
            return false;
        }
        return user.has_app_permission(APP_FINANCE, "finance:invoices:view")
            || user.has_app_permission(APP_FINANCE, "finance:invoices:create");
    }
    if normalized == "/pos/table/v1/tables" {
        return user.has_app_access(APP_MENU)
            && user.has_app_permission(APP_MENU, "menu:menus:view");
    }
    false
}

fn is_self_service_account_path(method: &Method, path: &str) -> bool {
    if *method != Method::GET && *method != Method::PUT {
        return false;
    }
    normalized_path(path) == "/hr/staff/v1/staff/me/contact"
}

fn has_feature_permission(user: &AuthUser, app_id: &str, permission: &str) -> bool {
    if app_id == APP_HUB {
        return user.has_dashboard_permission(permission) || user.is_business_admin();
    }
    user.has_app_permission(app_id, permission)
}

fn has_any_feature_permission(user: &AuthUser, app_id: &str, permissions: &[&str]) -> bool {
    permissions
        .iter()
        .any(|permission| has_feature_permission(user, app_id, permission))
}

fn insufficient_scope(required: &str) -> Response {
    let mut challenge = "Bearer error=\"insufficient_scope\"".to_string();
    if !required.is_empty() {
        challenge.push_str(&format!(", scope=\"{required}\""));
    }
    let mut response = onekit_error_response(StatusCode::FORBIDDEN, "insufficient_scope");
    if let Ok(value) = HeaderValue::from_str(&challenge) {
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, value);
    }
    response
}

fn business_mismatch_response() -> Response {
    json_response(
        StatusCode::CONFLICT,
        &serde_json::json!({
            "code": BUSINESS_MISMATCH_CODE,
            "message": BUSINESS_MISMATCH_MESSAGE,
        }),
    )
}

pub async fn auth_middleware(
    State(identity): State<Arc<IdentityService>>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    if is_anonymous(&path) {
        return next.run(request).await;
    }

    let auth_header = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    if auth_header.is_empty() {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    let token = auth_header
        .strip_prefix("Bearer ")
        .unwrap_or(&auth_header)
        .to_string();

    let claims = match identity.validate_token(&token).await {
        Ok(claims) => claims,
        Err(_) => return onekit_error_response(StatusCode::UNAUTHORIZED, "Unauthorized"),
    };

    let _ = request
        .headers()
        .get(PRODUCT_PLATFORM_HEADER)
        .and_then(|value| value.to_str().ok());

    let mut auth_user = AuthUser {
        user_id: claims.user_id,
        business_id: claims.business_id,
        session_id: claims.session_id,
        is_console_admin: claims.is_console_admin,
        platform: claims.platform,
        platform_user_id: claims.platform_user_id,
        plan_id: claims.plan_id,
        token,
        ip: String::new(),
        oauth_client_id: claims.oauth_client_id.clone(),
        oauth_scopes: parse_oauth_scopes(&claims.scope),
        ..Default::default()
    };

    let claimed_business_id = request
        .headers()
        .get("X-Business-Id")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .unwrap_or_default();
    if !claimed_business_id.is_empty() {
        let parsed = claimed_business_id.parse::<i64>().ok();
        if parsed.is_none()
            || parsed.unwrap_or(0) <= 0
            || auth_user.business_id <= 0
            || parsed.unwrap_or(0) != auth_user.business_id
        {
            return business_mismatch_response();
        }
    }

    if auth_user.is_oauth_token() {
        let (required, allowed) = required_oauth_scope(request.method(), &path);
        if !allowed {
            return insufficient_scope("");
        }
        if !required.is_empty() && !auth_user.has_oauth_scope(&required) {
            return insufficient_scope(&required);
        }
    }

    match identity
        .effective_access(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(access) => auth_user.effective_access = Some(access),
        Err(_) => {
            return onekit_error_response(StatusCode::UNAUTHORIZED, "Authorization unavailable")
        }
    }

    if !has_cross_app_read_access(request.method(), &path, &auth_user)
        && !is_self_service_account_path(request.method(), &path)
    {
        if let Some(app_id) = app_for_path(&path) {
            if !auth_user.has_app_access(app_id) {
                return onekit_error_response(
                    StatusCode::FORBIDDEN,
                    "You don't have permission to access this resource",
                );
            }
        }
        if let Some((app_id, permission)) = feature_permission_for_request(request.method(), &path)
        {
            let mut permissions = alternate_feature_permissions(request.method(), &path);
            permissions.push(permission);
            if !has_any_feature_permission(&auth_user, app_id, &permissions) {
                return onekit_error_response(
                    StatusCode::FORBIDDEN,
                    "You don't have permission to access this resource",
                );
            }
        }
    }

    match identity
        .provisioning_status(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(status) => {
            if let Some(status) = status.as_ref() {
                if !is_provisioning_path(&path) {
                    if !status.email_verified {
                        return onekit_error_response(
                            StatusCode::UNAUTHORIZED,
                            "Email verification required",
                        );
                    }
                    if status.password_change_required {
                        return onekit_error_response(
                            StatusCode::UNAUTHORIZED,
                            "Account activation required",
                        );
                    }
                    if status.mfa_required {
                        if !status.mfa_enrolled && !is_mfa_path(&path, false) {
                            return onekit_error_response(
                                StatusCode::UNAUTHORIZED,
                                "MFA enrollment required",
                            );
                        }
                        if status.mfa_enrolled && !is_mfa_path(&path, true) {
                            match identity
                                .is_mfa_verified(auth_user.business_id, auth_user.user_id)
                                .await
                            {
                                Ok(true) => {}
                                _ => {
                                    return onekit_error_response(
                                        StatusCode::UNAUTHORIZED,
                                        "MFA verification required",
                                    )
                                }
                            }
                        }
                    }
                }
            }
            auth_user.provisioning_status = status;
        }
        Err(_) => {
            return onekit_error_response(StatusCode::UNAUTHORIZED, "Authorization unavailable")
        }
    }

    request.extensions_mut().insert(auth_user);
    next.run(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flow_github_webhook_is_anonymous() {
        assert!(is_anonymous("/flow/github/webhook"));
        assert!(!is_anonymous("/flow/github/v2/connection"));
    }
}
