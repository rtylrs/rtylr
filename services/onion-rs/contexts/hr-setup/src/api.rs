use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::setup::v1::types::{
    CompleteSetupStepRequest, CompleteSetupStepResponse,
};

use crate::application::SetupService;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SetupService>) -> Router {
    Router::new()
        .route("/hr/setup/v1/steps", post(complete_setup_step))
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
