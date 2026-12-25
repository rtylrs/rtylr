use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::StoreCheckoutService;
use crate::domain::CheckoutCreateInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreCheckoutService>) -> Router {
    Router::new()
        .route("/store/checkout/create", post(create_checkout))
        .route("/store/checkout/complete", post(complete_checkout))
        .with_state(service)
}

#[derive(Serialize)]
struct CreateResponse {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct CompleteResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    customer_email: String,
    #[serde(default)]
    items: String,
    #[serde(default)]
    subtotal: f64,
    #[serde(default)]
    tax: f64,
    #[serde(default)]
    total: f64,
    #[serde(default)]
    marketing_opt_in: bool,
}

#[derive(Deserialize, Default)]
struct CompleteRequest {
    #[serde(default)]
    id: i64,
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large"))
}

fn decode_legacy_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let Some(start) = trimmed else {
        return Ok(T::default());
    };
    if &bytes[start..] == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

async fn resolve_business(
    service: &StoreCheckoutService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn create_checkout(
    State(service): State<Arc<StoreCheckoutService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.session_id.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "session_id is required");
    }
    if req.items.trim().is_empty() && (req.subtotal != 0.0 || req.tax != 0.0 || req.total != 0.0) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "catalog items are required for a non-zero checkout",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            auth_user.user_id,
            &CheckoutCreateInput {
                session_id: req.session_id,
                customer_email: req.customer_email,
                items: req.items,
                subtotal: req.subtotal,
                tax: req.tax,
                total: req.total,
                marketing_opt_in: req.marketing_opt_in,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create checkout",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Checkout created".to_string(),
        },
    )
}

async fn complete_checkout(
    State(service): State<Arc<StoreCheckoutService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CompleteRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .complete(business_id, req.id, auth_user.user_id)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete checkout",
        );
    }
    json_response(
        StatusCode::OK,
        &CompleteResponse {
            message: "Checkout completed".to_string(),
        },
    )
}
