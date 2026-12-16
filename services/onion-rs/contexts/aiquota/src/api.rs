use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hub::ai::v1::types::{
    AiQuotaSettings, AiQuotaStatus, GetAiQuotaSettingsRequest, GetAiQuotaSettingsResponse,
    GetAiUsageRequest, GetAiUsageResponse, UpdateAiQuotaSettingsRequest,
    UpdateAiQuotaSettingsResponse,
};

use crate::application::QuotaService;
use crate::domain::Mode;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(service: Arc<QuotaService>) -> Router {
    Router::new()
        .route("/hub/ai/v1/usage", get(get_ai_usage))
        .route(
            "/hub/ai/v1/quota-settings",
            get(get_ai_quota_settings).put(update_ai_quota_settings),
        )
        .with_state(service)
}

async fn get_ai_usage(
    State(service): State<Arc<QuotaService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetAiUsageRequest::default();
    if auth_user.user_id == 0 {
        return onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        );
    }
    let status = match service
        .status(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(status) => status,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load AI usage",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetAiUsageResponse {
            usage: Some(Box::new(AiQuotaStatus {
                plan_slug: status.plan_slug,
                mode: status.mode.as_str().to_string(),
                allowance_tokens: status.allowance_tokens,
                used_tokens: status.used_tokens,
                remaining_tokens: status.remaining_tokens,
                overage_tokens: status.overage_tokens,
                allow_overage: status.allow_overage,
                blocked: status.blocked,
                period_end: status.period_end.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            })),
        },
    )
}

async fn get_ai_quota_settings(
    State(service): State<Arc<QuotaService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetAiQuotaSettingsRequest::default();
    if auth_user.user_id == 0 {
        return onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        );
    }
    let mode = match service.get_mode(auth_user.business_id).await {
        Ok(mode) => mode,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to load AI quota settings",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetAiQuotaSettingsResponse {
            settings: Some(Box::new(AiQuotaSettings {
                mode: mode.as_str().to_string(),
            })),
        },
    )
}

async fn update_ai_quota_settings(
    State(service): State<Arc<QuotaService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let req: UpdateAiQuotaSettingsRequest = match trimmed {
        None => UpdateAiQuotaSettingsRequest::default(),
        Some(start) if &bytes[start..] == b"null" => UpdateAiQuotaSettingsRequest::default(),
        Some(_) => match serde_json::from_slice::<UpdateAiQuotaSettingsRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    if req.mode.is_empty() {
        return validation_error_response(vec!["mode is required".to_string()]);
    }
    if auth_user.user_id == 0 {
        return onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        );
    }
    if !can_update_settings(&auth_user) {
        return onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        );
    }
    let mode = match req.mode.as_str() {
        "pool" => Mode::Pool,
        "per_person" => Mode::PerPerson,
        _ => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "mode must be 'pool' or 'per_person'",
            )
        }
    };
    if service.set_mode(auth_user.business_id, mode).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update AI quota settings",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateAiQuotaSettingsResponse {
            settings: Some(Box::new(AiQuotaSettings {
                mode: mode.as_str().to_string(),
            })),
        },
    )
}

fn can_update_settings(user: &AuthUser) -> bool {
    user.is_business_admin() || user.has_dashboard_permission("hub:ai:quota:manage")
}
