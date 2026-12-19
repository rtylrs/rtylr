use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use serde::Serialize;
use voxie_contracts::contracts::hr::setup::v1::types::{
    CompleteSetupStepRequest, CompleteSetupStepResponse,
};

use crate::application::SetupService;
use crate::domain::is_valid_step_key;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

#[derive(Serialize)]
struct SetupStepPayload {
    step_key: String,
    completed_at: Option<i64>,
}

#[derive(Serialize)]
struct GetSetupStatusPayload {
    is_complete: bool,
    steps: Vec<SetupStepPayload>,
}

#[derive(Serialize)]
struct EmptyResponse {}

pub fn router(service: Arc<SetupService>) -> Router {
    Router::new()
        .route("/hr/setup/v1/steps", post(complete_setup_step))
        .route("/hr/setup/status", get(get_setup_status))
        .route(
            "/hr/setup/steps/{step_key}/complete",
            post(complete_setup_step_legacy),
        )
        .with_state(service)
}

fn require_manage_permission(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || (!auth_user.has_app_permission(APP_HR, "hr:employees:manage")
            && !auth_user.is_business_admin())
        || !auth_user.has_any_app_scope(APP_HR)
    {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

async fn get_setup_status(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let (steps, is_complete) = match service.get_setup_status(business_id).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get setup status",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetSetupStatusPayload {
            is_complete,
            steps: steps
                .into_iter()
                .map(|step| SetupStepPayload {
                    step_key: step.step_key,
                    completed_at: step.completed_at.map(|time| time.and_utc().timestamp()),
                })
                .collect(),
        },
    )
}

async fn complete_setup_step_legacy(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(step_key): Path<String>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    if step_key.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "step_key is required");
    }
    if !is_valid_step_key(&step_key) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid step key");
    }
    if service
        .complete_setup_step(business_id, &step_key)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete setup step",
        );
    }
    json_response(StatusCode::OK, &EmptyResponse {})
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

async fn complete_setup_step(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CompleteSetupStepRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.step_key.is_empty() {
        return validation_error_response(vec!["step_key is required".to_string()]);
    }
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    if service
        .complete_setup_step(business_id, &req.step_key)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete setup step",
        );
    }
    json_response(StatusCode::OK, &CompleteSetupStepResponse { step: None })
}
