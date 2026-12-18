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
use onion_platform::http::onekit_error_response;

const ANONYMOUS_ROUTES: &[&str] = &[
    "/health",
    "/version",
    "/invalidate-cache",
    "/flow/ws",
    "/quote",
    "/contact",
    "/newsletter",
    "/analytics/event",
    "/metrics",
];

const PROVISIONING_PATHS: &[&str] = &[
    "/hub/user/v1/users/me",
    "/hub/user/v1/users/password",
    "/common/auth/v1/verify-email",
    "/common/auth/v1/resend-verification",
    "/common/auth/v1/password-reset/confirm",
    "/common/auth/v1/invite/accept",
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
    let normalized = path.trim_start_matches('/').to_lowercase();
    if normalized == "common/oauth/v1/me" || normalized == "common/oauth/v1/revoke" {
        return (String::new(), true);
    }
    let app = normalized.split('/').next().unwrap_or("");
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

fn feature_permission_for_request(
    method: &Method,
    path: &str,
) -> Option<(&'static str, &'static str)> {
    let lower = normalized_path(path);
    if lower == "/caret"
        || lower.starts_with("/caret/")
        || lower == "/ai"
        || lower.starts_with("/ai/")
        || lower == "/hub/caret"
        || lower.starts_with("/hub/caret/")
        || lower == "/hub/ai"
        || lower.starts_with("/hub/ai/")
    {
        return Some((APP_HUB, "hub:dashboard:view"));
    }
    if lower.starts_with("/hub/dashboard") {
        return Some((APP_HUB, "hub:dashboard:view"));
    }
    if lower.starts_with("/pos/") && lower.contains("/cash") {
        if lower.contains("/drop") {
            return Some((APP_POS, "pos:cash:drop"));
        }
        if lower.contains("/pickup") {
            return Some((APP_POS, "pos:cash:pickup"));
        }
        if lower.contains("/approve") {
            return Some((APP_POS, "pos:cash:approve"));
        }
        return Some((APP_POS, "pos:cash:view"));
    }
    if lower.contains("/hr/benefit/") {
        if lower.contains("/benefits/enrollments") {
            // Self-service enrollment resolves the caller from the auth context.
        } else if *method == Method::GET {
            return Some((APP_HR, "hr:employees:view"));
        } else {
            return Some((APP_HR, "hr:employees:manage"));
        }
    }
    if lower.contains("/hr/dashboard/") && *method != Method::GET {
        return Some((APP_HR, "hr:employees:manage"));
    }
    if lower.contains("/hr/training/") {
        if *method == Method::GET {
            return Some((APP_HR, "hr:employees:view"));
        }
        return Some((APP_HR, "hr:employees:manage"));
    }
    if lower.contains("/crm/template") {
        return Some((APP_CRM, "crm:templates:manage"));
    }
    if lower.contains("/crm/feedback") {
        return Some((APP_CRM, "crm:customers:view"));
    }
    if lower.contains("/crm/settings") {
        return Some((APP_CRM, "crm:customers:edit"));
    }
    if lower.contains("/erp/settings") {
        if *method == Method::GET {
            return Some((APP_ERP, "erp:settings:view"));
        }
        return Some((APP_ERP, "erp:settings:manage"));
    }
    None
}

fn has_cross_app_read_access(method: &Method, path: &str, user: &AuthUser) -> bool {
    if *method != Method::GET {
        return false;
    }
    let normalized = normalized_path(path);
    if normalized != "/crm/customer/v1/customers" {
        return false;
    }
    if !user.has_app_access(APP_FINANCE) {
        return false;
    }
    user.has_app_permission(APP_FINANCE, "finance:invoices:view")
        || user.has_app_permission(APP_FINANCE, "finance:invoices:create")
}

fn has_feature_permission(user: &AuthUser, app_id: &str, permission: &str) -> bool {
    if app_id == APP_HUB {
        return user.has_dashboard_permission(permission) || user.is_business_admin();
    }
    user.has_app_permission(app_id, permission)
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

    if !has_cross_app_read_access(request.method(), &path, &auth_user) {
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
            if !has_feature_permission(&auth_user, app_id, permission) {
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
            let gate = status.as_ref();
            if let Some(status) = gate {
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
                        if status.mfa_enrolled && !is_mfa_path(&path, true) && !status.mfa_verified
                        {
                            return onekit_error_response(
                                StatusCode::UNAUTHORIZED,
                                "MFA verification required",
                            );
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
