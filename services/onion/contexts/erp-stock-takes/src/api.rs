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
use voxie_contracts::contracts::erp::stock_take::v1::types::{
    CreateStockTakeRequest, CreateStockTakeResponse, ListStockTakesRequest, ListStockTakesResponse,
    StockTake, StockTakeItem, UpdateStockTakeRequest, UpdateStockTakeResponse,
};

use crate::application::StockTakeService;
use crate::domain::{
    StockTake as DomainStockTake, StockTakeError, StockTakeInput, StockTakeItemInput,
    StockTakeUpdateInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StockTakeService>) -> Router {
    Router::new()
        .route(
            "/erp/stock-take/v1/stock-takes",
            get(list_stock_takes).post(create_stock_take),
        )
        .route(
            "/erp/stock-take/v1/stock-takes/{id}",
            axum::routing::put(update_stock_take),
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

fn format_optional_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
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
struct StockTakeItemOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    stock_take_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    product_id: i64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    expected_qty: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    counted_qty: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    variance: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
}

impl From<StockTakeItem> for StockTakeItemOutput {
    fn from(item: StockTakeItem) -> Self {
        Self {
            id: item.id,
            stock_take_id: item.stock_take_id,
            product_id: item.product_id,
            expected_qty: item.expected_qty,
            counted_qty: item.counted_qty,
            variance: item.variance,
            created_at: item.created_at,
        }
    }
}

#[derive(Serialize)]
struct StockTakeOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    warehouse_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<StockTakeItemOutput>,
    #[serde(skip_serializing_if = "String::is_empty")]
    started_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    completed_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
}

impl From<StockTake> for StockTakeOutput {
    fn from(stock_take: StockTake) -> Self {
        Self {
            id: stock_take.id,
            owner_id: stock_take.owner_id,
            warehouse_id: stock_take.warehouse_id,
            status: stock_take.status,
            notes: stock_take.notes,
            items: stock_take
                .items
                .into_iter()
                .map(StockTakeItemOutput::from)
                .collect(),
            started_at: stock_take.started_at,
            completed_at: stock_take.completed_at,
            created_at: stock_take.created_at,
        }
    }
}

#[derive(Serialize)]
struct ListStockTakesOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stock_takes: Vec<StockTakeOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    page_size: i64,
}

impl From<ListStockTakesResponse> for ListStockTakesOutput {
    fn from(response: ListStockTakesResponse) -> Self {
        Self {
            stock_takes: response
                .stock_takes
                .into_iter()
                .map(StockTakeOutput::from)
                .collect(),
            has_more: response.has_more,
            page: response.page,
            page_size: response.page_size,
        }
    }
}

#[derive(Serialize)]
struct CreateStockTakeOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    stock_take_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateStockTakeResponse> for CreateStockTakeOutput {
    fn from(response: CreateStockTakeResponse) -> Self {
        Self {
            stock_take_id: response.stock_take_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateStockTakeResponse> for MessageOutput {
    fn from(response: UpdateStockTakeResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn stock_take_payload(stock_take: DomainStockTake) -> StockTake {
    StockTake {
        id: stock_take.id,
        owner_id: stock_take.owner_id,
        warehouse_id: stock_take.warehouse_id,
        status: stock_take.status,
        notes: stock_take.notes,
        items: stock_take
            .items
            .into_iter()
            .map(|item| StockTakeItem {
                id: item.id,
                stock_take_id: item.stock_take_id,
                product_id: item.product_id,
                expected_qty: item.expected_qty,
                counted_qty: item.counted_qty,
                variance: item.variance,
                created_at: format_optional_time(item.created_at),
            })
            .collect(),
        started_at: format_optional_time(stock_take.started_at),
        completed_at: format_optional_time(stock_take.completed_at),
        created_at: format_time(stock_take.created_at),
    }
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
    service: &StockTakeService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn audit_actor_id(auth_user: &AuthUser) -> i64 {
    if auth_user.user_id > 0 {
        auth_user.user_id
    } else {
        0
    }
}

async fn list_stock_takes(
    State(service): State<Arc<StockTakeService>>,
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
    let req = ListStockTakesRequest { page, page_size };
    let _ = req.validate();
    if !auth_user.has_app_permission(APP_ERP, "erp:inventory:view") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = if req.page < 1 { 1 } else { req.page };
    let page_size = if req.page_size < 1 { 50 } else { req.page_size };
    let (stock_takes, has_more) = match service.list_stock_takes(business_id, page, page_size).await
    {
        Ok(result) => result,
        Err(error) => {
            eprintln!("Failed to list stock takes for business {business_id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list stock takes",
            );
        }
    };
    let response = ListStockTakesResponse {
        stock_takes: stock_takes.into_iter().map(stock_take_payload).collect(),
        has_more,
        page,
        page_size,
    };
    json_response(StatusCode::OK, &ListStockTakesOutput::from(response))
}

async fn create_stock_take(
    State(service): State<Arc<StockTakeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateStockTakeRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.warehouse_id {
        None => violations.push("warehouse_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("warehouse_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, "erp:inventory:adjust") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = req
        .items
        .into_iter()
        .map(|item| StockTakeItemInput {
            product_id: item.product_id,
            expected_qty: item.expected_qty,
            counted_qty: item.counted_qty,
        })
        .collect();
    let id = match service
        .create_stock_take_with_actor(
            business_id,
            StockTakeInput {
                warehouse_id: req.warehouse_id.unwrap_or(0),
                notes: req.notes,
                items,
            },
            audit_actor_id(&auth_user),
            &auth_user.ip,
        )
        .await
    {
        Ok(id) => id,
        Err(StockTakeError::ReferenceNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                &StockTakeError::ReferenceNotFound.to_string(),
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create stock take",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateStockTakeOutput::from(CreateStockTakeResponse {
            stock_take_id: id,
            message: "Stock take created successfully".to_string(),
        }),
    )
}

async fn update_stock_take(
    State(service): State<Arc<StockTakeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateStockTakeRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.status.is_empty() {
            body_violations.push("status is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, "erp:inventory:approve") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Stock take body is required");
    };
    let body = *body;
    let status = body.status;
    let valid_status = matches!(status.as_str(), "draft" | "in_progress" | "completed");
    if !valid_status {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid status. Must be one of: draft, in_progress, completed",
        );
    }
    let items = body
        .items
        .into_iter()
        .map(|item| StockTakeItemInput {
            product_id: item.product_id,
            expected_qty: item.expected_qty,
            counted_qty: item.counted_qty,
        })
        .collect();
    if let Err(error) = service
        .update_stock_take_with_actor(
            business_id,
            StockTakeUpdateInput {
                id: req.id,
                status,
                notes: body.notes,
                items,
            },
            audit_actor_id(&auth_user),
            &auth_user.ip,
        )
        .await
    {
        return match error {
            StockTakeError::NotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Stock take not found")
            }
            StockTakeError::ReferenceNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Stock take reference not found")
            }
            StockTakeError::AlreadyCompleted => {
                onekit_error_response(StatusCode::CONFLICT, "Stock take is already completed")
            }
            StockTakeError::Incomplete => onekit_error_response(
                StatusCode::CONFLICT,
                "Every stock-take item requires a physical count",
            ),
            StockTakeError::InsufficientStock => {
                onekit_error_response(StatusCode::CONFLICT, "Insufficient stock")
            }
            StockTakeError::Other(_) => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update stock take",
            ),
        };
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(UpdateStockTakeResponse {
            message: "Stock take updated successfully".to_string(),
        }),
    )
}

#[cfg(test)]
mod list_tests;
