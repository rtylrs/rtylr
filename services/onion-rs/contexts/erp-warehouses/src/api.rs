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
use voxie_contracts::contracts::erp::warehouse::v1::types::{
    CreateWarehouseRequest, CreateWarehouseResponse, DeleteWarehouseRequest,
    DeleteWarehouseResponse, ListWarehousesRequest, ListWarehousesResponse, UpdateWarehouseBody,
    UpdateWarehouseRequest, UpdateWarehouseResponse, Warehouse,
};

use crate::application::WarehouseService;
use crate::domain::WarehouseInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const MANAGE_WAREHOUSES: &str = "erp:warehouses:manage";
const READ_WAREHOUSE_PERMISSIONS: &[&str] = &[
    "erp:inventory:view",
    "erp:inventory:transfer",
    MANAGE_WAREHOUSES,
];

pub fn router(service: Arc<WarehouseService>) -> Router {
    Router::new()
        .route(
            "/erp/warehouse/v1/warehouses",
            get(list_warehouses).post(create_warehouse),
        )
        .route(
            "/erp/warehouse/v1/warehouses/{id}",
            axum::routing::put(update_warehouse).delete(delete_warehouse),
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

fn is_false(value: &bool) -> bool {
    !*value
}

fn has_any_permission(auth_user: &AuthUser, permissions: &[&str]) -> bool {
    permissions
        .iter()
        .any(|permission| auth_user.has_app_permission(APP_ERP, permission))
}

async fn resolve_business(
    service: &WarehouseService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

#[derive(Serialize)]
struct WarehouseOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    address: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    city: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    country: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    manager_name: String,
    #[serde(serialize_with = "serialize_i64_string")]
    capacity: i64,
    #[serde(skip_serializing_if = "is_false")]
    is_default: bool,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<Warehouse> for WarehouseOutput {
    fn from(warehouse: Warehouse) -> Self {
        Self {
            id: warehouse.id,
            owner_id: warehouse.owner_id,
            name: warehouse.name,
            address: warehouse.address,
            city: warehouse.city,
            country: warehouse.country,
            manager_name: warehouse.manager_name,
            capacity: warehouse.capacity,
            is_default: warehouse.is_default,
            is_active: warehouse.is_active,
            created_at: warehouse.created_at,
            updated_at: warehouse.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListWarehousesOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warehouses: Vec<WarehouseOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    limit: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    offset: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    total: i64,
}

impl From<ListWarehousesResponse> for ListWarehousesOutput {
    fn from(response: ListWarehousesResponse) -> Self {
        Self {
            warehouses: response
                .warehouses
                .into_iter()
                .map(WarehouseOutput::from)
                .collect(),
            has_more: response.has_more,
            limit: response.limit,
            offset: response.offset,
            total: response.total,
        }
    }
}

#[derive(Serialize)]
struct CreateWarehouseOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    warehouse_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateWarehouseResponse> for CreateWarehouseOutput {
    fn from(response: CreateWarehouseResponse) -> Self {
        Self {
            warehouse_id: response.warehouse_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateWarehouseResponse> for MessageOutput {
    fn from(response: UpdateWarehouseResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<DeleteWarehouseResponse> for MessageOutput {
    fn from(response: DeleteWarehouseResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn warehouse_payload(warehouse: crate::domain::Warehouse) -> Warehouse {
    Warehouse {
        id: warehouse.id,
        owner_id: warehouse.owner_id,
        name: warehouse.name,
        address: warehouse.address,
        city: warehouse.city,
        country: warehouse.country,
        manager_name: warehouse.manager_name,
        capacity: warehouse.capacity,
        is_default: warehouse.is_default,
        is_active: warehouse.is_active,
        created_at: format_time(warehouse.created_at),
        updated_at: format_time(warehouse.updated_at),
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

fn decode_optional_boxed_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<Box<T>>, Response> {
    if is_blank(bytes) {
        return Ok(None);
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(Some(Box::new(value))),
        Ok(None) => Ok(None),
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

async fn list_warehouses(
    State(service): State<Arc<WarehouseService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_i64(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i64(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = ListWarehousesRequest { limit, offset };
    let _ = req.validate();
    if !has_any_permission(&auth_user, READ_WAREHOUSE_PERMISSIONS) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let warehouses = match service.list_warehouses(business_id).await {
        Ok(warehouses) => warehouses,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list warehouses",
            )
        }
    };
    let response = ListWarehousesResponse {
        warehouses: warehouses.into_iter().map(warehouse_payload).collect(),
        ..Default::default()
    };
    json_response(StatusCode::OK, &ListWarehousesOutput::from(response))
}

async fn create_warehouse(
    State(service): State<Arc<WarehouseService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateWarehouseRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, MANAGE_WAREHOUSES) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create_warehouse(
            business_id,
            &WarehouseInput {
                name: req.name.trim().to_string(),
                address: req.address,
                city: req.city,
                country: req.country,
                manager_name: req.manager_name,
                capacity: req.capacity,
                is_default: req.is_default,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create warehouse",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateWarehouseOutput::from(CreateWarehouseResponse {
            warehouse_id: id,
            message: "Warehouse created successfully".to_string(),
        }),
    )
}

async fn update_warehouse(
    State(service): State<Arc<WarehouseService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateWarehouseBody>> = match decode_optional_boxed_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateWarehouseRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, MANAGE_WAREHOUSES) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Warehouse body is required");
    };
    if service
        .update_warehouse(
            business_id,
            req.id,
            &WarehouseInput {
                name: body.name.trim().to_string(),
                address: body.address,
                city: body.city,
                country: body.country,
                manager_name: body.manager_name,
                capacity: body.capacity,
                is_default: body.is_default,
                is_active: body.is_active,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update warehouse",
        );
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(UpdateWarehouseResponse {
            message: "Warehouse updated successfully".to_string(),
        }),
    )
}

async fn delete_warehouse(
    State(service): State<Arc<WarehouseService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteWarehouseRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if !auth_user.has_app_permission(APP_ERP, MANAGE_WAREHOUSES) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete_warehouse(business_id, req.id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete warehouse",
        );
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(DeleteWarehouseResponse {
            message: "Warehouse deleted successfully".to_string(),
        }),
    )
}
