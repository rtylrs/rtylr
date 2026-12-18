use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::json_response;
use serde_json::{json, Value};
use voxie_contracts::contracts::hr::department::v1::types::{
    CreateDepartmentRequest, CreateDepartmentResponse, DeleteDepartmentRequest,
    DeleteDepartmentResponse, DepartmentPayload, ListDepartmentsRequest, ListDepartmentsResponse,
    UpdateDepartmentBody, UpdateDepartmentRequest, UpdateDepartmentResponse,
};

use crate::application::DepartmentsService;
use crate::domain::{Department, DepartmentInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<DepartmentsService>) -> Router {
    Router::new()
        .route(
            "/hr/department/v1/departments",
            get(list_departments).post(create_department),
        )
        .route(
            "/hr/department/v1/departments/{id}",
            axum::routing::put(update_department).delete(delete_department),
        )
        .with_state(service)
}

fn legacy_error(
    status: StatusCode,
    code: &str,
    message: &str,
    violations: Option<Vec<String>>,
) -> Response {
    let mut body = serde_json::Map::new();
    body.insert("message".to_string(), Value::String(message.to_string()));
    body.insert("code".to_string(), Value::String(code.to_string()));
    if let Some(violations) = violations {
        if !violations.is_empty() {
            body.insert("violations".to_string(), json!(violations));
        }
    }
    json_response(status, &Value::Object(body))
}

fn validation_error(violations: Vec<String>) -> Response {
    let message = violations.join("; ");
    legacy_error(
        StatusCode::BAD_REQUEST,
        "validation_failed",
        &message,
        Some(violations),
    )
}

fn permission_denied() -> Response {
    legacy_error(StatusCode::FORBIDDEN, "forbidden", PERMISSION_DENIED, None)
}

async fn resolve_business(
    service: &DepartmentsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn require_department_manage_permission(
    service: &DepartmentsService,
    auth_user: &AuthUser,
    business_id: i64,
) -> Result<(), Response> {
    if !auth_user.has_any_app_scope(APP_HR) {
        return Err(permission_denied());
    }
    if auth_user.is_business_admin() || auth_user.has_app_permission(APP_HR, "hr:employees:manage")
    {
        return Ok(());
    }
    if business_id > 0
        && service
            .has_internal_department_permission(business_id, auth_user.user_id)
            .await
    {
        return Ok(());
    }
    Err(permission_denied())
}

fn unix_or_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn department_payload(department: Department) -> DepartmentPayload {
    DepartmentPayload {
        id: department.id,
        owner_id: department.owner_id,
        business_id: department.business_id,
        name: department.name,
        description: department.description,
        manager_staff_id: department.manager_staff_id,
        created_at: unix_or_zero(department.created_at),
        updated_at: unix_or_zero(department.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            legacy_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request_body_too_large",
                "request body too large",
                None,
            )
        })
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
    serde_json::from_slice::<T>(bytes).map_err(|_| {
        legacy_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_body",
            "invalid request body",
            None,
        )
    })
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        legacy_error(
            StatusCode::BAD_REQUEST,
            "invalid_path_parameter",
            "invalid path parameter id: must be an integer",
            None,
        )
    })
}

async fn list_departments(
    State(service): State<Arc<DepartmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListDepartmentsRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let departments = match service.list(business_id).await {
        Ok(departments) => departments,
        Err(_) => {
            return legacy_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Failed to list departments",
                None,
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListDepartmentsResponse {
            departments: departments.into_iter().map(department_payload).collect(),
        },
    )
}

async fn create_department(
    State(service): State<Arc<DepartmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateDepartmentRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error(vec!["name is required".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) =
        require_department_manage_permission(&service, &auth_user, business_id).await
    {
        return response;
    }
    if req.name.trim().is_empty() {
        return legacy_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "name is required",
            None,
        );
    }
    let id = match service
        .create(&DepartmentInput {
            owner_id: business_id,
            business_id,
            name: req.name,
            description: req.description,
            manager_staff_id: req.manager_staff_id,
            ..Default::default()
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return legacy_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "Failed to create department",
                None,
            )
        }
    };
    json_response(StatusCode::OK, &CreateDepartmentResponse { id })
}

async fn update_department(
    State(service): State<Arc<DepartmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateDepartmentBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateDepartmentBody>(&bytes) {
            Ok(value) => Some(Box::new(value)),
            Err(_) => {
                return legacy_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request_body",
                    "invalid request body",
                    None,
                )
            }
        }
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateDepartmentRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        if body.name.is_empty() {
            violations.push("body: name is required".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) =
        require_department_manage_permission(&service, &auth_user, business_id).await
    {
        return response;
    }
    if req.id <= 0 {
        return legacy_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "id is required",
            None,
        );
    }
    let Some(body) = req.body else {
        return legacy_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "name is required",
            None,
        );
    };
    if body.name.trim().is_empty() {
        return legacy_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "name is required",
            None,
        );
    }
    if service
        .update(
            business_id,
            &DepartmentInput {
                id: req.id,
                name: body.name,
                description: body.description,
                manager_staff_id: body.manager_staff_id,
                ..Default::default()
            },
        )
        .await
        .is_err()
    {
        return legacy_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Failed to update department",
            None,
        );
    }
    json_response(StatusCode::OK, &UpdateDepartmentResponse { success: true })
}

async fn delete_department(
    State(service): State<Arc<DepartmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteDepartmentRequest { id };
    if req.id <= 0 {
        return validation_error(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) =
        require_department_manage_permission(&service, &auth_user, business_id).await
    {
        return response;
    }
    if req.id <= 0 {
        return legacy_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "id is required",
            None,
        );
    }
    if service.delete(business_id, req.id).await.is_err() {
        return legacy_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "Failed to delete department",
            None,
        );
    }
    json_response(StatusCode::OK, &DeleteDepartmentResponse { success: true })
}
