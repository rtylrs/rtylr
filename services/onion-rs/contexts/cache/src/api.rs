use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use onion_platform::http::{internal_token_valid, json_response, onekit_error_response};
use serde::Deserialize;

use crate::application::CacheService;
use crate::domain::InvalidationError;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

#[derive(Clone)]
pub struct CacheApiState {
    pub service: Arc<CacheService>,
    pub internal_token: String,
}

#[derive(Debug, Deserialize)]
struct InvalidationRequest {
    #[serde(default, rename = "type")]
    invalidation_type: Option<String>,
    #[serde(default)]
    ids: Option<Vec<String>>,
}

pub fn router(state: CacheApiState) -> Router {
    Router::new()
        .route("/invalidate-cache", post(invalidate_cache))
        .with_state(state)
}

async fn invalidate_cache(State(state): State<CacheApiState>, request: Request) -> Response {
    let (parts, body) = request.into_parts();

    if !internal_token_valid(&parts.headers, &state.internal_token) {
        return onekit_error_response(StatusCode::FORBIDDEN, "Forbidden");
    }

    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
        }
    };

    let request = match decode_request(&bytes) {
        Ok(value) => value,
        Err(()) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request body"),
    };

    match state
        .service
        .invalidate_group(
            request.invalidation_type.as_deref().unwrap_or(""),
            request.ids.as_deref().unwrap_or(&[]),
        )
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "status": "ok" })),
        Err(InvalidationError::UnknownGroup) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "unknown cache invalidation group")
        }
        Err(InvalidationError::InvalidRequest) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid cache invalidation request",
        ),
    }
}

fn decode_request(bytes: &[u8]) -> Result<InvalidationRequest, ()> {
    let trimmed_start = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let Some(start) = trimmed_start else {
        return Ok(InvalidationRequest {
            invalidation_type: None,
            ids: None,
        });
    };
    let trimmed = &bytes[start..];
    if trimmed == b"null" {
        return Ok(InvalidationRequest {
            invalidation_type: None,
            ids: None,
        });
    }
    serde_json::from_slice::<InvalidationRequest>(bytes).map_err(|_| ())
}

pub fn default_router(service: Arc<CacheService>, internal_token: String) -> Router {
    router(CacheApiState {
        service,
        internal_token,
    })
}
