use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, json_response, parse_query_i32, validation_error_response,
};
use voxie_contracts::contracts::hub::security::v1::types as security;

use crate::security::domain::{LoginEntry, SecurityError, SignedInDevice};
use crate::security::service::SecurityService;
use crate::util::{error, fmt_ts_zero, permission_denied};

pub fn router(service: Arc<SecurityService>) -> Router {
    Router::new()
        .route("/hub/security/v1/state", get(get_security_state))
        .route("/hub/security/v1/login-history", get(login_history))
        .route(
            "/hub/security/v1/invalidate-sessions",
            post(invalidate_sessions),
        )
        .route("/hub/security/v1/2fa", patch(update_2fa))
        .route(
            "/hub/security/v1/organization/mfa",
            patch(update_organization_mfa),
        )
        .route("/hub/security/v1/mfa/enroll", post(begin_mfa_enrollment))
        .route(
            "/hub/security/v1/mfa/enroll/confirm",
            post(complete_mfa_enrollment),
        )
        .route("/hub/security/v1/mfa/verify", post(verify_mfa))
        .route("/hub/security/v1/mfa/recovery", post(use_mfa_recovery_code))
        .with_state(service)
}

fn require_authenticated(auth_user: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    match auth_user {
        Some(Extension(user)) => Ok(user),
        None => Err(error(StatusCode::UNAUTHORIZED, "Unauthorized")),
    }
}

fn can_manage_organization_mfa(user: &AuthUser) -> bool {
    user.has_dashboard_permission("hub:security:manage") || user.is_business_admin()
}

fn security_guard_error(error_value: &SecurityError) -> Option<Response> {
    match error_value {
        SecurityError::StepUpRequired => Some(error(
            StatusCode::FORBIDDEN,
            "Recent MFA verification required before changing security settings",
        )),
        SecurityError::StepUpUnavailable => Some(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Security settings are temporarily unavailable",
        )),
        SecurityError::MFAAttemptsExceeded => Some(error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many MFA code attempts, try again later",
        )),
        _ => None,
    }
}

async fn resolve_business(service: &SecurityService, user: &AuthUser) -> Result<i64, Response> {
    service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn login_entry_payload(entry: LoginEntry) -> security::LoginEntry {
    security::LoginEntry {
        id: entry.id,
        email: entry.email,
        method: entry.method,
        ip: entry.ip,
        user_agent: entry.user_agent,
        success: entry.success,
        created_at: fmt_ts_zero(entry.created_at),
    }
}

fn signed_in_device_payload(device: SignedInDevice, session_id: i64) -> security::ActiveSession {
    security::ActiveSession {
        id: device.id.to_string(),
        ip: device.ip,
        user_agent: device.user_agent,
        created_at: fmt_ts_zero(device.signed_in_at),
        is_current: device.id == session_id,
    }
}

async fn get_security_state(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let settings = match service.get_settings(user.user_id).await {
        Ok(settings) => settings,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get security settings",
            )
        }
    };
    let organization_mfa_enforced = match service.get_organization_mfa_enforced(business_id).await {
        Ok(value) => value,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get organization security settings",
            )
        }
    };
    // This route also answers before the code check, so that the page can ask for
    // the code. The devices are listed only after it.
    let mfa_verified = user
        .provisioning_status
        .as_ref()
        .is_some_and(|status| status.mfa_verified);
    let devices = if mfa_verified {
        match service
            .signed_in_devices(user.user_id, user.session_id)
            .await
        {
            Ok(devices) => devices,
            Err(_) => {
                return error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to get signed in devices",
                )
            }
        }
    } else {
        Vec::new()
    };
    json_response(
        StatusCode::OK,
        &security::GetSecurityStateResponse {
            state: Some(Box::new(security::SecurityState {
                two_factor_enabled: settings.two_factor_enabled,
                mfa_required: settings.mfa_required || organization_mfa_enforced,
                mfa_enrolled: settings.mfa_enrolled,
                organization_mfa_enforced,
                can_manage_organization_mfa: can_manage_organization_mfa(&user),
                active_sessions: devices
                    .into_iter()
                    .map(|device| signed_in_device_payload(device, user.session_id))
                    .collect(),
                mfa_verified: Some(mfa_verified),
            })),
        },
    )
}

async fn login_history(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let (entries, total, has_more, resolved_page, resolved_page_size) = match service
        .get_login_history(user.user_id, i64::from(page), i64::from(page_size))
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get login history",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &security::LoginHistoryResponse {
            history: entries.into_iter().map(login_entry_payload).collect(),
            total: total as i32,
            page: resolved_page as i32,
            page_size: resolved_page_size as i32,
            has_more,
        },
    )
}

async fn invalidate_sessions(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let _req: security::InvalidateSessionsRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if let Err(error_value) = service.invalidate_all_sessions(user.user_id).await {
        if let Some(response) = security_guard_error(&error_value) {
            return response;
        }
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to invalidate sessions",
        );
    }
    json_response(
        StatusCode::OK,
        &security::InvalidateSessionsResponse {
            message: "All sessions invalidated".into(),
        },
    )
}

async fn update_2fa(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: security::Update2FARequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if !req.enabled {
        let business_id = match resolve_business(&service, &user).await {
            Ok(id) => id,
            Err(response) => return response,
        };
        let organization_mfa_enforced =
            match service.get_organization_mfa_enforced(business_id).await {
                Ok(value) => value,
                Err(_) => {
                    return error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Failed to get organization security settings",
                    )
                }
            };
        if organization_mfa_enforced {
            return error(StatusCode::CONFLICT, "MFA is required by your organization");
        }
    }
    if let Err(error_value) = service.set_two_factor(user.user_id, req.enabled).await {
        if let Some(response) = security_guard_error(&error_value) {
            return response;
        }
        if matches!(error_value, SecurityError::MFAEnforcedByOrganization) {
            return error(StatusCode::CONFLICT, "MFA is required by your organization");
        }
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update 2FA settings",
        );
    }
    let message = if req.enabled {
        "Two-factor authentication enabled"
    } else {
        "Two-factor authentication disabled"
    };
    json_response(
        StatusCode::OK,
        &security::Update2FAResponse {
            message: message.into(),
        },
    )
}

async fn update_organization_mfa(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: security::UpdateOrganizationMFAEnforcementRequest = match contract_body(request).await
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if !can_manage_organization_mfa(&user) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .set_organization_mfa_enforced(business_id, req.enabled)
        .await
        .is_err()
    {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update organization MFA policy",
        );
    }
    json_response(
        StatusCode::OK,
        &security::UpdateOrganizationMFAEnforcementResponse {
            enforced: req.enabled,
        },
    )
}

async fn begin_mfa_enrollment(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let _req: security::BeginMFAEnrollmentRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    match service.begin_mfa_enrollment(user.user_id).await {
        Ok((secret, otpauth_uri)) => json_response(
            StatusCode::OK,
            &security::BeginMFAEnrollmentResponse {
                secret,
                otpauth_uri,
            },
        ),
        Err(error_value) => {
            if let Some(response) = security_guard_error(&error_value) {
                return response;
            }
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to begin MFA enrollment",
            )
        }
    }
}

async fn complete_mfa_enrollment(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: security::CompleteMFAEnrollmentRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.code.is_empty() {
        return validation_error_response(vec!["code is required".into()]);
    }
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    match service
        .complete_mfa_enrollment(user.user_id, &req.code)
        .await
    {
        Ok(recovery_codes) => json_response(
            StatusCode::OK,
            &security::CompleteMFAEnrollmentResponse {
                verified: true,
                recovery_codes,
            },
        ),
        Err(error_value) => {
            if let Some(response) = security_guard_error(&error_value) {
                return response;
            }
            if matches!(
                error_value,
                SecurityError::MFAInvalidCode | SecurityError::MFAEnrollmentMissing
            ) {
                return error(
                    StatusCode::BAD_REQUEST,
                    "MFA code is invalid or enrollment has expired",
                );
            }
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to complete MFA enrollment",
            )
        }
    }
}

async fn verify_mfa(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: security::VerifyMFARequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.code.is_empty() {
        return validation_error_response(vec!["code is required".into()]);
    }
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    match service.verify_mfa(user.user_id, &req.code).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &security::VerifyMFAResponse { verified: true },
        ),
        Err(SecurityError::MFAAttemptsExceeded) => error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many MFA code attempts, try again later",
        ),
        Err(SecurityError::MFAInvalidCode) => {
            error(StatusCode::UNAUTHORIZED, "MFA code is invalid")
        }
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to verify MFA"),
    }
}

async fn use_mfa_recovery_code(
    State(service): State<Arc<SecurityService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: security::UseMFARecoveryCodeRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.code.is_empty() {
        return validation_error_response(vec!["code is required".into()]);
    }
    let user = match require_authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    match service.use_mfa_recovery_code(user.user_id, &req.code).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &security::UseMFARecoveryCodeResponse { verified: true },
        ),
        Err(SecurityError::MFAAttemptsExceeded) => error(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many MFA code attempts, try again later",
        ),
        Err(SecurityError::MFAInvalidCode) => {
            error(StatusCode::UNAUTHORIZED, "MFA recovery code is invalid")
        }
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to verify MFA recovery code",
        ),
    }
}
