use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use onion_identity::application::IdentityService;
use onion_platform::access_policy::is_anonymous_route;
use onion_platform::auth::{AuthUser, PRODUCT_PLATFORM_HEADER};
use onion_platform::authorization::{
    EffectiveAccess, APP_CRM, APP_ERP, APP_FINANCE, APP_FLOW, APP_HR, APP_HUB, APP_INSIGHTS,
    APP_MENU, APP_POS, APP_RECRUIT,
};
use onion_platform::feature_access::{
    alternate_feature_permissions, feature_permission_for_request,
};
use onion_platform::http::{json_response, onekit_error_response};
use onion_platform::tenant::with_verified_membership;

const BUSINESS_MISMATCH_CODE: &str = "business_mismatch";
const BUSINESS_MISMATCH_MESSAGE: &str =
    "Your active business has changed. Reload the page to continue.";

const PROVISIONING_PATHS: &[&str] = &[
    "/hub/user/v1/users/me",
    "/hub/user/v1/users/password",
    "/common/auth/v1/verify-email",
    "/common/auth/v1/resend-verification",
];

pub(crate) fn normalized_path(path: &str) -> String {
    path.trim_end_matches('/').to_lowercase()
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

/// Menu items are grouped by the ERP catalogue's categories, so the Menu app
/// lists and edits them through the ERP category routes. The handlers check the
/// menu or ERP permission again.
fn has_menu_category_access(method: &Method, path: &str, user: &AuthUser) -> bool {
    let normalized = normalized_path(path);
    let Some(rest) = normalized.strip_prefix("/erp/category/v1/categories") else {
        return false;
    };
    let one_category = rest
        .strip_prefix('/')
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
    let permission = match *method {
        Method::GET if rest.is_empty() => "menu:menus:view",
        Method::POST if rest.is_empty() => "menu:menus:edit",
        Method::PUT if rest == "/order" => "menu:menus:edit",
        Method::PUT | Method::DELETE if one_category => "menu:menus:edit",
        _ => return false,
    };
    user.has_app_access(APP_MENU)
        && (user.has_app_permission(APP_MENU, permission)
            || (*method != Method::GET && user.has_app_permission(APP_MENU, "menu:categories:edit")))
}

fn is_self_service_account_path(method: &Method, path: &str) -> bool {
    if *method != Method::GET && *method != Method::PUT {
        return false;
    }
    normalized_path(path) == "/hr/staff/v1/staff/me/contact"
}

/// A business's locations are shared by every app, so Settings manages them
/// without POS. The handler lets members read and owners and admins change them.
fn is_business_location_path(path: &str) -> bool {
    match normalized_path(path).strip_prefix("/pos/location/v1/locations") {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix('/')
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())),
        None => false,
    }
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

fn bind_business_access(user: &mut AuthUser, access: EffectiveAccess) -> bool {
    if access.business_id <= 0 || (user.business_id > 0 && user.business_id != access.business_id) {
        return false;
    }
    // A default resolved during authorization must stay fixed for downstream tenant checks.
    user.business_id = access.business_id;
    user.effective_access = Some(access);
    true
}

pub async fn auth_middleware(
    State(identity): State<Arc<IdentityService>>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_string();
    if is_anonymous_route(&path) {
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

    let remote_addr = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(address)| address.to_string())
        .unwrap_or_default();
    let mut auth_user = AuthUser {
        user_id: claims.user_id,
        business_id: claims.business_id,
        session_id: claims.session_id,
        is_console_admin: claims.is_console_admin,
        platform: claims.platform,
        platform_user_id: claims.platform_user_id,
        plan_id: claims.plan_id,
        token,
        ip: remote_addr,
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

    // A late default would change the business key for a retry of an unscoped write.
    if auth_user.business_id <= 0
        && matches!(
            *request.method(),
            Method::POST | Method::PUT | Method::PATCH
        )
    {
        return business_mismatch_response();
    }

    let (status, membership_verified) = match identity
        .request_access(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(request_access) => {
            let verified = request_access.membership_verified();
            if !bind_business_access(&mut auth_user, request_access.access) {
                return business_mismatch_response();
            }
            auth_user.business = Some(request_access.business);
            (request_access.provisioning, verified)
        }
        Err(_) => {
            return onekit_error_response(StatusCode::UNAUTHORIZED, "Authorization unavailable")
        }
    };

    if !has_cross_app_read_access(request.method(), &path, &auth_user)
        && !has_menu_category_access(request.method(), &path, &auth_user)
        && !is_self_service_account_path(request.method(), &path)
        && !is_business_location_path(&path)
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

    if !is_provisioning_path(&path) {
        let denied = if !status.email_verified {
            Some("Email verification required")
        } else if status.password_change_required {
            Some("Account activation required")
        } else if !status.mfa_required {
            None
        } else if !status.mfa_enrolled {
            (!is_mfa_path(&path, false)).then_some("MFA enrollment required")
        } else {
            (!status.mfa_verified && !is_mfa_path(&path, true))
                .then_some("MFA verification required")
        };
        if let Some(message) = denied {
            return onekit_error_response(StatusCode::UNAUTHORIZED, message);
        }
    }
    auth_user.provisioning_status = Some(status);

    let (business_id, user_id) = (auth_user.business_id, auth_user.user_id);
    request.extensions_mut().insert(auth_user);
    if membership_verified {
        with_verified_membership(business_id, user_id, next.run(request)).await
    } else {
        next.run(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_location_routes_skip_the_pos_app_gate() {
        for path in [
            "/pos/location/v1/locations",
            "/pos/location/v1/locations/",
            "/pos/location/v1/locations/42",
        ] {
            assert!(is_business_location_path(path), "{path}");
        }
        for path in [
            "/pos/location/v1/locationsx",
            "/pos/location/v1/locations/42/terminals",
            "/pos/location/v1/locations/../../orders/v1/orders",
            "/pos/location/v1/locations/abc",
            "/pos/terminal/v1/terminals",
            "/pos/location/v1",
        ] {
            assert!(!is_business_location_path(path), "{path}");
        }
    }

    #[test]
    fn flow_github_webhook_is_anonymous() {
        assert!(is_anonymous_route("/flow/github/webhook"));
        assert!(!is_anonymous_route("/flow/github/v2/connection"));
    }

    fn menu_member(permissions: &[&str]) -> AuthUser {
        AuthUser {
            effective_access: Some(EffectiveAccess {
                apps: vec![onion_platform::authorization::EffectiveAppAccess {
                    app_id: APP_MENU.into(),
                    licensed: true,
                    has_access: true,
                    permissions: permissions.iter().map(|p| p.to_string()).collect(),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn menu_resource_grants_do_not_unlock_other_editors() {
        let items = menu_member(&["menu:items:edit"]);
        let media = menu_member(&["menu:media:edit"]);
        let categories = menu_member(&["menu:categories:edit"]);
        for (method, path, item_ok, media_ok) in [
            (Method::POST, "/pos/menu-item/v1/menu-items", true, false),
            (Method::PUT, "/pos/menu-item/v1/menu-items/17", true, false),
            (Method::PUT, "/hub/menu/v1/menu/branch-items", true, false),
            (Method::GET, "/hub/menu/v1/menu/banners", false, true),
            (Method::POST, "/hub/menu/v1/menu/banners", false, true),
            (Method::DELETE, "/hub/menu/v1/menu/banners/1", false, true),
            (Method::PUT, "/hub/menu/v1/branding/profile", false, false),
            (Method::PUT, "/hub/menu/v1/menu", false, false),
        ] {
            let (app, permission) = feature_permission_for_request(&method, path).unwrap();
            let mut keys = alternate_feature_permissions(&method, path);
            keys.push(permission);
            assert_eq!(has_any_feature_permission(&items, app, &keys), item_ok, "{path}");
            assert_eq!(has_any_feature_permission(&media, app, &keys), media_ok, "{path}");
            assert!(!has_any_feature_permission(&categories, app, &keys));
        }
    }

    #[test]
    fn a_new_expense_or_bill_opens_supplier_names_and_reading_finance_does_not() {
        let passes = |permissions: &[&str], method: Method, path: &str| {
            let mut user = menu_member(permissions);
            user.effective_access.as_mut().unwrap().apps[0].app_id = "finance".into();
            let (app, permission) = feature_permission_for_request(&method, path).unwrap();
            let mut keys = alternate_feature_permissions(&method, path);
            keys.push(permission);
            has_any_feature_permission(&user, app, &keys)
        };
        let names = "/finance/expenses/v1/suppliers";
        for (permission, opens) in [
            ("finance:expenses:create", true),
            ("finance:bills:manage", true),
            ("finance:expenses:view", false),
            ("finance:bills:view", false),
        ] {
            let held = [permission];
            assert_eq!(passes(&held, Method::GET, names), opens, "{permission}");
        }
        let bills = ["finance:bills:manage"];
        let expenses = "/finance/expenses/v1/expenses";
        assert!(!passes(&bills, Method::GET, expenses));
        assert!(!passes(&bills, Method::POST, expenses));
        let erp = "/erp/supplier/v1/suppliers";
        assert!(!passes(&["finance:expenses:create"], Method::GET, erp));
    }

    #[test]
    fn the_history_permission_alone_opens_history_and_nothing_else() {
        let member = |permissions: &[&str]| {
            let mut user = menu_member(permissions);
            user.effective_access.as_mut().unwrap().apps[0].app_id = APP_POS.into();
            user
        };
        let passes = |user: &AuthUser, method: Method, path: &str| {
            let (app, permission) = feature_permission_for_request(&method, path).unwrap();
            let mut keys = alternate_feature_permissions(&method, path);
            keys.push(permission);
            has_any_feature_permission(user, app, &keys)
        };
        let history = "/pos/audit/v1/audit";
        let reader = member(&["pos:history:view"]);
        assert!(passes(&reader, Method::GET, history));
        assert!(passes(&member(&["pos:orders:view"]), Method::GET, history));
        for refused in [member(&[]), member(&["pos:register:use"])] {
            assert!(!passes(&refused, Method::GET, history));
        }
        for (method, path) in [
            (Method::GET, "/pos/orders/v1/orders"),
            (Method::GET, "/pos/terminal/v1/terminals"),
            (Method::GET, "/pos/register-review/v1/entries"),
            (Method::GET, "/pos/customer/v1/customers"),
            (Method::POST, "/pos/register-slip/v1/prints"),
        ] {
            assert!(!passes(&reader, method, path), "{path}");
        }
    }

    #[test]
    fn menu_members_reach_the_shared_categories_and_no_other_erp_route() {
        let editor = menu_member(&["menu:menus:view", "menu:menus:edit"]);
        let categories = menu_member(&["menu:menus:view", "menu:categories:edit"]);
        let viewer = menu_member(&["menu:menus:view"]);
        let none = menu_member(&[]);
        let list = "/erp/category/v1/categories";
        let one = "/erp/category/v1/categories/12";
        for (method, path, editor_ok, viewer_ok) in [
            (Method::GET, list, true, true),
            (Method::GET, "/erp/category/v1/categories/", true, true),
            (Method::POST, list, true, false),
            (Method::PUT, one, true, false),
            (Method::DELETE, one, true, false),
            (Method::GET, one, false, false),
            (
                Method::PUT,
                "/erp/category/v1/categories/order",
                true,
                false,
            ),
            (
                Method::POST,
                "/erp/category/v1/categories/order",
                false,
                false,
            ),
            (
                Method::DELETE,
                "/erp/category/v1/categories/order",
                false,
                false,
            ),
            (Method::PUT, "/erp/category/v1/categories/abc", false, false),
            (
                Method::DELETE,
                "/erp/category/v1/categories/12a",
                false,
                false,
            ),
            (Method::POST, one, false, false),
            (Method::DELETE, list, false, false),
            (
                Method::PUT,
                "/erp/category/v1/categories/12/move",
                false,
                false,
            ),
            (Method::GET, "/erp/product/v1/products", false, false),
            (Method::POST, "/erp/brand/v1/brands", false, false),
        ] {
            assert_eq!(
                has_menu_category_access(&method, path, &editor),
                editor_ok,
                "editor {method} {path}"
            );
            assert_eq!(has_menu_category_access(&method, path, &categories), editor_ok);
            assert_eq!(
                has_menu_category_access(&method, path, &viewer),
                viewer_ok,
                "viewer {method} {path}"
            );
            assert!(!has_menu_category_access(&method, path, &none));
        }
    }
}

#[cfg(test)]
mod access_request;

#[cfg(test)]
mod business_access;

#[cfg(test)]
mod hr_record_access;

#[cfg(test)]
mod hr_self_service;

#[cfg(test)]
mod hr_staff_list;
