use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use onion_platform::json::GoFloat;
use serde::{Deserialize, Serialize};

use crate::application::StoreShippingService;
use crate::domain::{ShippingMethod, ShippingMethodInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreShippingService>) -> Router {
    Router::new()
        .route(
            "/store/shipping",
            get(list_shipping)
                .post(create_shipping)
                .put(update_shipping)
                .delete(delete_shipping),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct ShippingMethodPayload {
    id: i64,
    owner_id: i64,
    business_id: i64,
    name: String,
    price: GoFloat,
    estimated_days: i32,
    is_active: bool,
    created_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    methods: Vec<ShippingMethodPayload>,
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

#[derive(Serialize)]
struct DeleteResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    estimated_days: i32,
    #[serde(default)]
    is_active: bool,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    estimated_days: i32,
    #[serde(default)]
    is_active: bool,
}

#[derive(Deserialize, Default)]
struct DeleteRequest {
    #[serde(default)]
    id: i64,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => format_rfc3339_nano(time.and_utc()),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn shipping_payload(method: ShippingMethod) -> ShippingMethodPayload {
    ShippingMethodPayload {
        id: method.id,
        owner_id: method.owner_id,
        business_id: method.business_id,
        name: method.name,
        price: GoFloat(method.price),
        estimated_days: method.estimated_days,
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

fn has_json_body(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .any(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

async fn resolve_business(
    service: &StoreShippingService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_shipping(
    State(service): State<Arc<StoreShippingService>>,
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
                "Failed to list shipping methods",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            methods: items.into_iter().map(shipping_payload).collect(),
        },
    )
}

async fn create_shipping(
    State(service): State<Arc<StoreShippingService>>,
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
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if req.price < 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Price cannot be negative");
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
            &ShippingMethodInput {
                name: req.name,
                price: req.price,
                estimated_days: req.estimated_days,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create shipping method",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Shipping method created".to_string(),
        },
    )
}

async fn update_shipping(
    State(service): State<Arc<StoreShippingService>>,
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
            &ShippingMethodInput {
                name: req.name,
                price: req.price,
                estimated_days: req.estimated_days,
                is_active: req.is_active,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update shipping method",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Shipping method updated".to_string(),
        },
    )
}

async fn delete_shipping(
    State(service): State<Arc<StoreShippingService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: DeleteRequest = if has_json_body(&bytes) {
        match decode_legacy_body(&bytes) {
            Ok(value) => value,
            Err(response) => return response,
        }
    } else {
        let id = match first_query_value(raw_query.as_deref(), "id") {
            None => 0,
            Some(value) => match value.parse::<i64>() {
                Ok(parsed) => parsed,
                Err(_) => {
                    return onekit_error_response(
                        StatusCode::BAD_REQUEST,
                        &format!(
                            "invalid query parameter \"id\": strconv.ParseInt: parsing \"{value}\": invalid syntax"
                        ),
                    )
                }
            },
        };
        DeleteRequest { id }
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
    if service.delete(business_id, req.id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete shipping method",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteResponse {
            message: "Shipping method deleted".to_string(),
        },
    )
}
