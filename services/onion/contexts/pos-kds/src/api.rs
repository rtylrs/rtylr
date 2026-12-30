use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::kds::v1::types::{
    KDSItem as ContractKdsItem, KDSOrder as ContractKdsOrder, ListKDSOrdersResponse,
    UpdateKDSItemStatusBody, UpdateKDSItemStatusResponse,
};

use crate::application::KdsService;
use crate::domain::{normalize_item_status, KdsError, UpdateItemStatusInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW: &str = "pos:orders:view";

pub fn router(service: Arc<KdsService>) -> Router {
    Router::new()
        .route("/pos/kds/v1/orders", get(list_kds_orders))
        .route(
            "/pos/kds/v1/{order_id}/items/{item_id}",
            axum::routing::put(update_kds_item_status),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_optional_body(bytes: &[u8]) -> Result<Option<UpdateKDSItemStatusBody>, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(None),
        Some(start) if &bytes[start..] == b"null" => Ok(None),
        Some(_) => serde_json::from_slice::<UpdateKDSItemStatusBody>(bytes)
            .map(Some)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn parse_path_i64(raw: &str, field: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {field}: must be an integer"),
        )
    })
}

async fn resolve_business(service: &KdsService, auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 || !auth_user.has_app_permission(APP_POS, VIEW) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_kds_orders(
    State(service): State<Arc<KdsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let orders = match service.list_active_orders(business_id).await {
        Ok(orders) => orders,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list KDS orders",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListKDSOrdersResponse {
            orders: orders
                .into_iter()
                .map(|order| ContractKdsOrder {
                    id: order.id,
                    order_number: order.order_number,
                    r#type: order.order_type,
                    status: order.status,
                    table_id: order.table_id,
                    customer_name: order.customer_name,
                    kitchen_notes: order.kitchen_notes,
                    notes: order.notes,
                    created_at: format_time(order.created_at),
                    items: order
                        .items
                        .into_iter()
                        .map(|item| ContractKdsItem {
                            id: item.id,
                            order_id: item.order_id,
                            name: item.name,
                            quantity: item.quantity,
                            notes: item.notes,
                            status: item.status,
                        })
                        .collect(),
                })
                .collect(),
        },
    )
}

async fn update_kds_item_status(
    State(service): State<Arc<KdsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path((raw_order_id, raw_item_id)): Path<(String, String)>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body = match decode_optional_body(&bytes) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let order_id = match parse_path_i64(&raw_order_id, "order_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let item_id = match parse_path_i64(&raw_item_id, "item_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if order_id <= 0 {
        violations.push("order_id must be greater than 0".to_string());
    }
    if item_id <= 0 {
        violations.push("item_id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        if body.status.is_empty() {
            violations.push("body: status is required".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Status is required");
    };
    if body.status.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Status is required");
    }
    if order_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid order ID");
    }
    if item_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid item ID");
    }
    let status = match normalize_item_status(&body.status) {
        Ok(status) => status,
        Err(error) => return onekit_error_response(StatusCode::BAD_REQUEST, &error),
    };
    match service
        .update_item_status(&UpdateItemStatusInput {
            owner_id: auth_user.user_id,
            business_id,
            order_id,
            item_id,
            status,
        })
        .await
    {
        Ok(_) => json_response(
            StatusCode::OK,
            &UpdateKDSItemStatusResponse {
                message: "Item status updated".to_string(),
            },
        ),
        Err(KdsError::ItemNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Item not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update item status",
        ),
    }
}
