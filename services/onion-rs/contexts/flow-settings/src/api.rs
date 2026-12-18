use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::flow::setting::v1::types::{
    GetUserSettingsRequest, GetUserSettingsResponse, UpdateUserSettingsRequest,
    UpdateUserSettingsResponse,
};

use crate::application::FlowSettingsService;
use crate::domain::UserSettings;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<FlowSettingsService>) -> Router {
    Router::new()
        .route(
            "/flow/setting/v1/settings",
            get(get_user_settings).put(update_user_settings),
        )
        .with_state(service)
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn get_user_settings(
    State(service): State<Arc<FlowSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetUserSettingsRequest::default();
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    match service.get_user_settings(auth_user.user_id).await {
        Ok(settings) => json_response(
            StatusCode::OK,
            &GetUserSettingsResponse {
                task_assigned: settings.task_assigned,
                task_comments: settings.task_comments,
                mentions: settings.mentions,
                status_changes: settings.status_changes,
                weekly_digest: settings.weekly_digest,
                email_notifications: settings.email_notifications,
                sidebar_preferences: if settings.sidebar_preferences_json.is_empty() {
                    None
                } else {
                    Some(settings.sidebar_preferences_json)
                },
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error"),
    }
}

async fn update_user_settings(
    State(service): State<Arc<FlowSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateUserSettingsRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let sidebar_preferences_json = match req.sidebar_preferences {
        Some(value) => value,
        None => match service.get_user_settings(auth_user.user_id).await {
            Ok(current) => current.sidebar_preferences_json,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error",
                )
            }
        },
    };
    if service
        .update_user_settings(&UserSettings {
            user_id: auth_user.user_id,
            task_assigned: req.task_assigned.unwrap_or(false),
            task_comments: req.task_comments.unwrap_or(false),
            mentions: req.mentions.unwrap_or(false),
            status_changes: req.status_changes.unwrap_or(false),
            weekly_digest: req.weekly_digest.unwrap_or(false),
            email_notifications: req.email_notifications.unwrap_or(false),
            sidebar_preferences_json,
        })
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error");
    }
    json_response(StatusCode::OK, &UpdateUserSettingsResponse {})
}
