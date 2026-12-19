use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::StorePaymentsService;
use crate::domain::{PaymentMethod, PaymentMethodInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StorePaymentsService>) -> Router {
    Router::new()
        .route(
            "/store/payments",
            get(list_payments).post(create_payment).put(update_payment),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct PaymentMethodPayload {
    id: i64,
    owner_id: i64,
    business_id: i64,
    provider: String,
    is_active: bool,
    created_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    methods: Vec<PaymentMethodPayload>,
}

#[derive(Serialize)]
struct CreateResponse {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct UpdateResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    provider: String,
    #[serde(default)]
    config: String,
    #[serde(default)]
    is_active: bool,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    provider: String,
    #[serde(default)]
    config: String,
    #[serde(default)]
    is_active: bool,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => format_rfc3339_nano(time.and_utc()),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn payment_payload(method: PaymentMethod) -> PaymentMethodPayload {
    PaymentMethodPayload {
        id: method.id,
        owner_id: method.owner_id,
        business_id: method.business_id,
        provider: method.provider,
        is_active: method.is_active,
        created_at: format_time(method.created_at),
    }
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
    service: &StorePaymentsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_payments(
    State(service): State<Arc<StorePaymentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list payment methods",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            methods: items.into_iter().map(payment_payload).collect(),
        },
    )
}

async fn create_payment(
    State(service): State<Arc<StorePaymentsService>>,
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
    if req.provider.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Provider is required");
    }
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            auth_user.user_id,
            business_id,
            &PaymentMethodInput {
                provider: req.provider,
                config: req.config,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create payment method",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Payment method created".to_string(),
        },
    )
}

async fn update_payment(
    State(service): State<Arc<StorePaymentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateRequest = match decode_legacy_body(&bytes) {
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
        .update(
            business_id,
            req.id,
            &PaymentMethodInput {
                provider: req.provider,
                config: req.config,
                is_active: req.is_active,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update payment method",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Payment method updated".to_string(),
        },
    )
}
