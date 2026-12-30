use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use voxie_contracts::contracts::pos::floor::v1::types::{
    CreateFloorRequest, CreateFloorResponse, DeleteFloorRequest, DeleteFloorResponse, Floor,
    ListFloorsResponse, UpdateFloorBody, UpdateFloorRequest, UpdateFloorResponse,
};

use crate::application::FloorsService;
use crate::domain::{FloorInput, FloorUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW: &str = "pos:orders:view";
const MANAGE: &str = "pos:terminals:manage";

pub fn router(service: Arc<FloorsService>) -> Router {
    Router::new()
        .route("/pos/floor/v1/floors", get(list_floors).post(create_floor))
        .route(
            "/pos/floor/v1/floors/{id}",
            axum::routing::put(update_floor).delete(delete_floor),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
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
    service: &FloorsService,
    auth_user: &AuthUser,
    permission: &str,
) -> Result<i64, Response> {
    if !auth_user.has_app_permission(APP_POS, permission) {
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

async fn list_floors(
    State(service): State<Arc<FloorsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let branch_id = match parse_query_i64(raw_query.as_deref(), "branch_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user, VIEW).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let floors = match service.list(business_id, branch_id).await {
        Ok(floors) => floors,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list floors",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListFloorsResponse {
            floors: floors
                .into_iter()
                .map(|floor| Floor {
                    id: floor.id,
                    business_id: floor.business_id,
                    branch_id: floor.branch_id,
                    name: floor.name,
                    sort_order: floor.sort_order,
                    is_active: floor.is_active,
                    created_at: format_time(floor.created_at),
                })
                .collect(),
        },
    )
}

async fn create_floor(
    State(service): State<Arc<FloorsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateFloorRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.branch_id {
        None => violations.push("branch_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("branch_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    match req.sort_order {
        None => violations.push("sort_order is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("sort_order must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user, MANAGE).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let id = match service
        .create(&FloorInput {
            business_id,
            branch_id: req.branch_id.unwrap_or(0),
            name: req.name,
            sort_order: req.sort_order.unwrap_or(0),
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create floor",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateFloorResponse {
            floor_id: id,
            message: "Floor created successfully".to_string(),
        },
    )
}

async fn update_floor(
    State(service): State<Arc<FloorsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateFloorBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateFloorBody>(&bytes) {
            Ok(value) => Some(Box::new(value)),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        }
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateFloorRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        match body.sort_order {
            None => body_violations.push("sort_order is required"),
            Some(value) if value <= 0 => body_violations.push("sort_order must be greater than 0"),
            Some(_) => {}
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user, MANAGE).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    };
    if body.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if service
        .update(&FloorUpdateInput {
            id: req.id,
            business_id,
            name: body.name,
            sort_order: body.sort_order.unwrap_or(0),
        })
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update floor");
    }
    json_response(
        StatusCode::OK,
        &UpdateFloorResponse {
            message: "Floor updated successfully".to_string(),
        },
    )
}

async fn delete_floor(
    State(service): State<Arc<FloorsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteFloorRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user, MANAGE).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete(business_id, req.id).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete floor");
    }
    json_response(
        StatusCode::OK,
        &DeleteFloorResponse {
            message: "Floor deleted successfully".to_string(),
        },
    )
}
