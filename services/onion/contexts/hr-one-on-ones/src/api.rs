use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::one_on_one::v1::types::{
    CreateOneOnOneRequest, CreateOneOnOneResponse, ListOneOnOnesResponse, OneOnOne,
};

use crate::application::OneOnOnesService;
use crate::domain::{
    is_valid_scheduled_at, normalize_action_items, normalize_status, OneOnOneError, OneOnOneInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<OneOnOnesService>) -> Router {
    Router::new()
        .route(
            "/hr/one-on-one/v1/one-on-ones",
            get(list_one_on_ones).post(create_one_on_one),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn require_hr_manage(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.has_app_permission(APP_HR, "hr:employees:manage")
        && auth_user.has_any_app_scope(APP_HR)
    {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

async fn resolve_business(
    service: &OneOnOnesService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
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

async fn list_one_on_ones(
    State(service): State<Arc<OneOnOnesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_hr_manage(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list one-on-ones",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListOneOnOnesResponse {
            one_on_ones: items
                .into_iter()
                .map(|item| OneOnOne {
                    id: item.id,
                    owner_id: item.owner_id,
                    manager_id: item.manager_id,
                    staff_id: item.staff_id,
                    scheduled_at: format_time(item.scheduled_at),
                    notes: item.notes,
                    action_items: item.action_items,
                    status: item.status,
                    created_at: format_time(item.created_at),
                })
                .collect(),
        },
    )
}

async fn create_one_on_one(
    State(service): State<Arc<OneOnOnesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    if let Err(response) = require_hr_manage(&auth_user) {
        return response;
    }
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateOneOnOneRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.manager_id {
        None => violations.push("manager_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("manager_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.staff_id {
        None => violations.push("staff_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("staff_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    if req.scheduled_at.is_empty() {
        violations.push("scheduled_at is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let manager_id = req.manager_id.unwrap_or(0);
    let staff_id = req.staff_id.unwrap_or(0);
    if manager_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "managerId is required");
    }
    if staff_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "staffId is required");
    }
    if req.scheduled_at.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "scheduledAt is required");
    }
    if !is_valid_scheduled_at(&req.scheduled_at) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "scheduledAt is not a valid date");
    }
    let status = match normalize_status(&req.status) {
        Ok(status) => status,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "status must be scheduled, completed or cancelled",
            )
        }
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &OneOnOneInput {
                manager_id,
                staff_id,
                scheduled_at: req.scheduled_at,
                notes: req.notes,
                action_items: normalize_action_items(&req.action_items),
                status,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(OneOnOneError::StaffNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Staff member not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create one-on-one",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateOneOnOneResponse {
            id,
            message: "One-on-one created successfully".to_string(),
        },
    )
}
