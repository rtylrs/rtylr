use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_ERP;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::erp::stock_transfer::v1::types::{
    CreateStockTransferItemRequest, CreateStockTransferRequest, UpdateStockTransferStatusBody,
    UpdateStockTransferStatusRequest,
};

use crate::application::StockTransferService;
use crate::domain::{
    is_invalid_stock_transfer_error, StockTransfer, StockTransferInput, StockTransferItem,
    StockTransferItemInput, INSUFFICIENT_STOCK, STOCK_TRANSFER_NOT_FOUND,
    STOCK_TRANSFER_REFERENCE_NOT_FOUND, STOCK_TRANSFER_STATUS_CANCELLED,
    STOCK_TRANSFER_STATUS_DRAFT, STOCK_TRANSFER_STATUS_IN_TRANSIT, STOCK_TRANSFER_STATUS_RECEIVED,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW_PERMISSION: &str = "erp:inventory:view";
const TRANSFER_PERMISSION: &str = "erp:inventory:transfer";

pub fn router(service: Arc<StockTransferService>) -> Router {
    Router::new()
        .route(
            "/erp/stock-transfer/v1/stock-transfers",
            get(list_stock_transfers).post(create_stock_transfer),
        )
        .route(
            "/erp/stock-transfer/v1/stock-transfers/{id}/status",
            axum::routing::patch(update_stock_transfer_status),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct StockTransferItemOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    transfer_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    product_id: i64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    quantity: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
}

impl From<StockTransferItem> for StockTransferItemOutput {
    fn from(item: StockTransferItem) -> Self {
        Self {
            id: item.id,
            transfer_id: item.transfer_id,
            product_id: item.product_id,
            quantity: item.quantity,
            created_at: format_time(item.created_at),
        }
    }
}

#[derive(Serialize)]
struct StockTransferOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    from_warehouse_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    to_warehouse_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<StockTransferItemOutput>,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<StockTransfer> for StockTransferOutput {
    fn from(transfer: StockTransfer) -> Self {
        Self {
            id: transfer.id,
            owner_id: transfer.owner_id,
            from_warehouse_id: transfer.from_warehouse_id,
            to_warehouse_id: transfer.to_warehouse_id,
            status: transfer.status,
            notes: transfer.notes,
            items: transfer
                .items
                .into_iter()
                .map(StockTransferItemOutput::from)
                .collect(),
            created_at: format_time(transfer.created_at),
            updated_at: format_time(transfer.updated_at),
        }
    }
}

#[derive(Serialize)]
struct ListStockTransfersOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stock_transfers: Vec<StockTransferOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page_size: i64,
}

#[derive(Serialize)]
struct CreateStockTransferOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    transfer_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) {
        return Ok(T::default());
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Ok(T::default()),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
    }
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn resolve_business(
    service: &StockTransferService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn validate_create_item(item: &CreateStockTransferItemRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match item.product_id {
        None => violations.push("product_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("product_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match item.quantity {
        None => violations.push("quantity is required".to_string()),
        Some(value) if value <= 0.0 => {
            violations.push("quantity must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn validate_create_stock_transfer(req: &CreateStockTransferRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.from_warehouse_id {
        None => violations.push("from_warehouse_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("from_warehouse_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.to_warehouse_id {
        None => violations.push("to_warehouse_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("to_warehouse_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.items.is_empty() {
        violations.push("items must have at least 1 items".to_string());
    }
    for item in &req.items {
        let item_violations = validate_create_item(item);
        if !item_violations.is_empty() {
            violations.push(format!("items: {}", item_violations.join("; ")));
        }
    }
    violations
}

fn validate_update_status_body(body: &UpdateStockTransferStatusBody) -> Vec<String> {
    let mut violations = Vec::new();
    if body.status.is_empty() {
        violations.push("status is required".to_string());
    }
    violations
}

fn validate_update_status(req: &UpdateStockTransferStatusRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let body_violations = validate_update_status_body(body);
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    violations
}

async fn list_stock_transfers(
    State(service): State<Arc<StockTransferService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page = match parse_query_i64(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_query_i64(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !auth_user.has_app_permission(APP_ERP, VIEW_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = if page < 1 { 1 } else { page };
    let page_size = if page_size < 1 { 50 } else { page_size };
    let (transfers, has_more) = match service
        .list_stock_transfers(business_id, page, page_size)
        .await
    {
        Ok(result) => result,
        Err(error) => {
            eprintln!("Failed to list stock transfers for business {business_id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list stock transfers",
            );
        }
    };
    json_response(
        StatusCode::OK,
        &ListStockTransfersOutput {
            stock_transfers: transfers
                .into_iter()
                .map(StockTransferOutput::from)
                .collect(),
            has_more,
            page,
            page_size,
        },
    )
}

async fn create_stock_transfer(
    State(service): State<Arc<StockTransferService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateStockTransferRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_stock_transfer(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, TRANSFER_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = req
        .items
        .iter()
        .map(|item| StockTransferItemInput {
            product_id: item.product_id.unwrap_or(0),
            quantity: item.quantity.unwrap_or(0.0),
        })
        .collect();
    let input = StockTransferInput {
        from_warehouse_id: req.from_warehouse_id.unwrap_or(0),
        to_warehouse_id: req.to_warehouse_id.unwrap_or(0),
        notes: req.notes,
        items,
    };
    let id = match service.create_stock_transfer(business_id, &input).await {
        Ok(id) => id,
        Err(error) => {
            if is_invalid_stock_transfer_error(&error) {
                return onekit_error_response(StatusCode::BAD_REQUEST, &error);
            }
            if error == STOCK_TRANSFER_REFERENCE_NOT_FOUND {
                return onekit_error_response(StatusCode::NOT_FOUND, &error);
            }
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create stock transfer",
            );
        }
    };
    json_response(
        StatusCode::OK,
        &CreateStockTransferOutput {
            transfer_id: id,
            message: "Stock transfer created successfully".to_string(),
        },
    )
}

async fn update_stock_transfer_status(
    State(service): State<Arc<StockTransferService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateStockTransferStatusRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let violations = validate_update_status(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, TRANSFER_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Status body is required");
    };
    let status = body.status;
    if !matches!(
        status.as_str(),
        STOCK_TRANSFER_STATUS_DRAFT
            | STOCK_TRANSFER_STATUS_IN_TRANSIT
            | STOCK_TRANSFER_STATUS_RECEIVED
            | STOCK_TRANSFER_STATUS_CANCELLED
    ) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid status. Must be one of: draft, in_transit, received, cancelled",
        );
    }
    if let Err(error) = service
        .update_stock_transfer_status(business_id, req.id, &status)
        .await
    {
        if error == STOCK_TRANSFER_NOT_FOUND {
            return onekit_error_response(StatusCode::NOT_FOUND, "Stock transfer not found");
        }
        if error == STOCK_TRANSFER_REFERENCE_NOT_FOUND {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Stock transfer reference not found",
            );
        }
        if is_invalid_stock_transfer_error(&error) {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error);
        }
        if error == INSUFFICIENT_STOCK {
            return onekit_error_response(StatusCode::CONFLICT, "Insufficient stock");
        }
        eprintln!("Failed to update stock transfer {id} for business {business_id}: {error}");
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update stock transfer status",
        );
    }
    json_response(
        StatusCode::OK,
        &MessageOutput {
            message: "Stock transfer status updated successfully".to_string(),
        },
    )
}

#[cfg(test)]
mod list_tests;
