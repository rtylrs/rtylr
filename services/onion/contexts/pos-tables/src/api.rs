use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{APP_MENU, APP_POS};
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::table::v1::types::{
    CreateTableRequest, CreateTableResponse, DeleteTableResponse, ListTablesResponse,
    Table as ContractTable, UpdateTableBody, UpdateTableResponse,
};

use crate::application::TablesService;
use crate::domain::{valid_table_status, TableError, TableInput, TableUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<TablesService>) -> Router {
    Router::new()
        .route("/pos/table/v1/tables", get(list_tables).post(create_table))
        .route(
            "/pos/table/v1/tables/{id}",
            axum::routing::put(update_table).delete(delete_table),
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

fn decode_json<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<Option<T>, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(None),
        Some(start) if &bytes[start..] == b"null" => Ok(None),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map(Some)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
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

/// The till lists tables, and the Menu app lists them for its QR codes.
fn may_list(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:orders:view")
        || user.has_app_permission(APP_MENU, "menu:menus:view")
}

fn may_change(user: &AuthUser) -> bool {
    user.has_app_permission(APP_POS, "pos:terminals:manage")
}

async fn resolve_business(
    service: &TablesService,
    auth_user: &AuthUser,
    allowed: fn(&AuthUser) -> bool,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 || !allowed(auth_user) {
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

fn table_to_contract(table: crate::domain::Table) -> ContractTable {
    ContractTable {
        id: table.id,
        owner_id: table.owner_id,
        location_id: table.location_id,
        label: table.label,
        seats: table.seats,
        status: table.status,
        created_at: format_time(table.created_at),
        updated_at: format_time(table.updated_at),
    }
}

async fn list_tables(
    State(service): State<Arc<TablesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user, may_list).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.list(business_id).await {
        Ok(tables) => json_response(
            StatusCode::OK,
            &ListTablesResponse {
                tables: tables.into_iter().map(table_to_contract).collect(),
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list tables"),
    }
}

async fn create_table(
    State(service): State<Arc<TablesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTableRequest = match decode_json(&bytes) {
        Ok(Some(value)) => value,
        Ok(None) => CreateTableRequest::default(),
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.label.is_empty() {
        violations.push("label is required".to_string());
    }
    match req.seats {
        None => violations.push("seats is required".to_string()),
        Some(value) if value <= 0 => violations.push("seats must be greater than 0".to_string()),
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user, may_change).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.label.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Label is required");
    }
    match service
        .create(&TableInput {
            owner_id: auth_user.user_id,
            business_id,
            location_id: req.location_id,
            label: req.label,
            seats: req.seats.unwrap_or(0),
        })
        .await
    {
        Ok(id) => json_response(
            StatusCode::OK,
            &CreateTableResponse {
                table_id: id,
                message: "Table created successfully".to_string(),
            },
        ),
        Err(TableError::LocationNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create table")
        }
    }
}

async fn update_table(
    State(service): State<Arc<TablesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body = match decode_json::<UpdateTableBody>(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        let mut body_violations = Vec::new();
        if body.label.is_empty() {
            body_violations.push("label is required".to_string());
        }
        match body.seats {
            None => body_violations.push("seats is required".to_string()),
            Some(value) if value <= 0 => {
                body_violations.push("seats must be greater than 0".to_string())
            }
            Some(_) => {}
        }
        if body.status.is_empty() {
            body_violations.push("status is required".to_string());
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user, may_change).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Label is required");
    };
    if body.label.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Label is required");
    }
    let mut status = body.status.trim().to_string();
    if status.is_empty() {
        status = "available".to_string();
    }
    if !valid_table_status(&status) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid table status");
    }
    match service
        .update(&TableUpdateInput {
            id,
            owner_id: auth_user.user_id,
            business_id,
            location_id: body.location_id,
            label: body.label,
            seats: body.seats.unwrap_or(0),
            status,
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateTableResponse {
                message: "Table updated successfully".to_string(),
            },
        ),
        Err(TableError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Table not found")
        }
        Err(TableError::LocationNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update table")
        }
    }
}

async fn delete_table(
    State(service): State<Arc<TablesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user, may_change).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteTableResponse {
                message: "Table deleted successfully".to_string(),
            },
        ),
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete table")
        }
    }
}
