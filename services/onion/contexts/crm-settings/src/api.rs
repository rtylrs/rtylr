use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::crm::settings::v1::types::{
    GetSettingsResponse, Settings, UpdateSettingsRequest, UpdateSettingsResponse,
};

use crate::application::CrmSettingsService;
use crate::domain::SettingsInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<CrmSettingsService>) -> Router {
    Router::new()
        .route(
            "/crm/settings/v1/settings",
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
        owner_id: settings.owner_id,
        default_consent: settings.default_consent,
        from_email: settings.from_email,
        from_name: settings.from_name,
        sms_sender_id: settings.sms_sender_id,
        timezone: settings.timezone,
        created_at: format_time(settings.created_at),
        updated_at: format_time(settings.updated_at),
    }
}

async fn get_settings(
    State(service): State<Arc<CrmSettingsService>>,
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
                "Failed to get CRM settings",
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
    State(service): State<Arc<CrmSettingsService>>,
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
    if auth_user.user_id == 0 {
        return permission_denied();
    }
    if !auth_user.is_business_admin() {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    if service
        .upsert(&SettingsInput {
            owner_id: auth_user.user_id,
            business_id,
            default_consent: req.default_consent,
            from_email: req.from_email,
            from_name: req.from_name,
            sms_sender_id: req.sms_sender_id,
            // Empty is stored as NULL, which follows the business zone.
            timezone: req.timezone.trim().to_string(),
        })
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update CRM settings",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateSettingsResponse {
            message: "CRM settings updated successfully".to_string(),
        },
    )
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;
