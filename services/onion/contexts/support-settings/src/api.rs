use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::support::settings::v1::types::{
    GetSettingsResponse, Settings, UpdateSettingsRequest, UpdateSettingsResponse,
};

use crate::application::SupportSettingsService;
use crate::domain::SettingsInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SupportSettingsService>) -> Router {
    Router::new()
        .route(
            "/support/settings/v1/settings",
            get(get_settings).put(update_settings),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn settings_payload(settings: crate::domain::Settings) -> Settings {
    Settings {
        id: settings.id,
        business_id: settings.business_id,
        auto_assign: settings.auto_assign,
        sla_hours: settings.sla_hours,
        business_hours: settings.business_hours,
        notification_email: settings.notification_email,
        created_at: format_time(settings.created_at),
        updated_at: format_time(settings.updated_at),
    }
}

async fn get_settings(
    State(service): State<Arc<SupportSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id == 0 {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let settings = match service.get(business_id).await {
        Ok(settings) => settings,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get support settings",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetSettingsResponse {
            settings: Some(Box::new(settings_payload(settings))),
        },
    )
}

async fn update_settings(
    State(service): State<Arc<SupportSettingsService>>,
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
    let req: UpdateSettingsRequest = match trimmed {
        None => UpdateSettingsRequest::default(),
        Some(start) if &bytes[start..] == b"null" => UpdateSettingsRequest::default(),
        Some(_) => match serde_json::from_slice::<UpdateSettingsRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };

    let mut violations = Vec::new();
    match req.sla_hours {
        None => violations.push("sla_hours is required".to_string()),
        Some(value) => {
            if value <= 0 {
                violations.push("sla_hours must be greater than 0".to_string());
            }
            if value > 1000 {
                violations.push("sla_hours must be less than or equal to 1000".to_string());
            }
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let sla_hours = req.sla_hours.unwrap_or(0);
    if sla_hours <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "SLA hours must be greater than 0");
    }
    if sla_hours > 1000 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "SLA hours must not exceed 1000");
    }
    if auth_user.user_id == 0 {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    match service
        .upsert(&SettingsInput {
            business_id,
            auto_assign: req.auto_assign,
            sla_hours,
            business_hours: req.business_hours,
            notification_email: req.notification_email,
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateSettingsResponse {
                message: "Support settings updated".to_string(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update support settings",
        ),
    }
}
