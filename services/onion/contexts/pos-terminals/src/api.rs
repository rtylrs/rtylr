use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::{AuthUser, PosLocationScope};
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::terminal::v1::types::{
    CreateTerminalRequest, CreateTerminalResponse, HeartbeatTerminalRequest,
    HeartbeatTerminalResponse, ListTerminalsResponse, Terminal, UpdateTerminalBody,
    UpdateTerminalRequest, UpdateTerminalResponse,
};

use crate::application::TerminalsService;
use crate::domain::{Branches, Caller, TerminalError, TerminalInput, TerminalUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const MANAGE: &str = "pos:terminals:manage";

pub fn router(service: Arc<TerminalsService>) -> Router {
    Router::new()
        .route(
            "/pos/terminal/v1/terminals",
            get(list_terminals).post(create_terminal),
        )
        .route(
            "/pos/terminal/v1/terminals/{id}",
            axum::routing::put(update_terminal),
        )
        .route(
            "/pos/terminal/v1/terminals/heartbeat",
            axum::routing::post(heartbeat_terminal),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn format_optional_time(value: Option<chrono::NaiveDateTime>) -> Option<String> {
    value.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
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

fn require_any_terminal_permission(
    auth_user: &AuthUser,
    permissions: &[&str],
) -> Result<(), Response> {
    if !auth_user.has_any_app_scope(APP_POS) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    if permissions
        .iter()
        .any(|permission| auth_user.has_app_permission(APP_POS, permission))
    {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

fn require_terminal_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    require_any_terminal_permission(auth_user, &[permission])
}

async fn resolve_business(
    service: &TerminalsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

/// Locations any of the permissions covers for this user's role.
fn role_branches(auth_user: &AuthUser, permissions: &[&str]) -> Branches {
    permissions
        .iter()
        .map(
            |permission| match auth_user.pos_location_scope(permission) {
                Some(PosLocationScope::BusinessWide) => Branches::All,
                Some(PosLocationScope::Restricted(ids)) => Branches::Only(ids),
                None => Branches::Only(Vec::new()),
            },
        )
        .fold(Branches::Only(Vec::new()), Branches::union)
}

fn caller(auth_user: &AuthUser, permissions: &[&str]) -> Caller {
    Caller {
        user_id: auth_user.user_id,
        every_location: auth_user.runs_every_pos_location(),
        role: role_branches(auth_user, permissions),
    }
}

/// The POS tells this apart from a missing permission by its code.
fn not_assigned() -> Response {
    let body: std::collections::HashMap<&str, &str> = [
        ("code", "POS_NOT_ASSIGNED_TO_LOCATION"),
        ("message", "Not assigned to this location"),
    ]
    .into();
    json_response(StatusCode::FORBIDDEN, &body)
}

fn terminal_payload(terminal: crate::domain::Terminal) -> Terminal {
    Terminal {
        id: terminal.id,
        business_id: terminal.business_id,
        branch_id: terminal.branch_id,
        name: terminal.name,
        device_id: terminal.device_id,
        is_active: terminal.is_active,
        last_seen_at: format_optional_time(terminal.last_seen_at),
        created_at: format_time(terminal.created_at),
    }
}

async fn list_terminals(
    State(service): State<Arc<TerminalsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_any_terminal_permission(&auth_user, &["pos:orders:view", MANAGE])
    {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let caller = caller(&auth_user, &["pos:orders:view", MANAGE]);
    let terminals = match service.list(business_id, &caller).await {
        Ok(terminals) => terminals,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list terminals",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTerminalsResponse {
            terminals: terminals.into_iter().map(terminal_payload).collect(),
        },
    )
}

async fn create_terminal(
    State(service): State<Arc<TerminalsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTerminalRequest = match decode_json(&bytes) {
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
    if req.device_id.is_empty() {
        violations.push("device_id is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_terminal_permission(&auth_user, MANAGE) {
        return response;
    }
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if req.branch_id.unwrap_or(0) == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Branch ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let device_id = req.device_id;
    let id = match service
        .create(
            &TerminalInput {
                business_id,
                account: auth_user.user_id,
                branch_id: req.branch_id.unwrap_or(0),
                name: req.name,
                device_id: Some(device_id),
            },
            &caller(&auth_user, &[MANAGE]),
        )
        .await
    {
        Ok(id) => id,
        Err(TerminalError::NotAllowed) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(TerminalError::LocationNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(TerminalError::NotAssigned) => return not_assigned(),
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create terminal",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateTerminalResponse {
            terminal_id: id,
            message: "Terminal created successfully".to_string(),
        },
    )
}

async fn update_terminal(
    State(service): State<Arc<TerminalsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateTerminalBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateTerminalBody>(&bytes) {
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
    let req = UpdateTerminalRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        match body.branch_id {
            None => body_violations.push("branch_id is required"),
            Some(value) if value <= 0 => body_violations.push("branch_id must be greater than 0"),
            Some(_) => {}
        }
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if body.device_id.is_empty() {
            body_violations.push("device_id is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_terminal_permission(&auth_user, MANAGE) {
        return response;
    }
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    };
    if body.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let device_id = body.device_id;
    match service
        .update(
            &TerminalUpdateInput {
                id: req.id,
                business_id,
                account: auth_user.user_id,
                branch_id: body.branch_id.unwrap_or(0),
                name: body.name,
                device_id: Some(device_id),
                is_active: body.is_active,
                expected_branch_id: None,
            },
            &caller(&auth_user, &[MANAGE]),
        )
        .await
    {
        Err(TerminalError::NotAllowed) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(TerminalError::NotAssigned) => not_assigned(),
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateTerminalResponse {
                message: "Terminal updated successfully".to_string(),
            },
        ),
        Err(TerminalError::TerminalNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Terminal not found")
        }
        Err(TerminalError::TerminalMoved) => onekit_error_response(
            StatusCode::CONFLICT,
            "The terminal was moved meanwhile. Reload and try again.",
        ),
        Err(TerminalError::LocationNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update terminal",
        ),
    }
}

async fn heartbeat_terminal(
    State(service): State<Arc<TerminalsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: HeartbeatTerminalRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.terminal_id {
        None => violations.push("terminal_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("terminal_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_terminal_permission(&auth_user, MANAGE) {
        return response;
    }
    let terminal_id = req.terminal_id.unwrap_or(0);
    if terminal_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Terminal ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.heartbeat(terminal_id, business_id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &HeartbeatTerminalResponse {
                message: "Heartbeat updated successfully".to_string(),
            },
        ),
        Err(TerminalError::TerminalNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Terminal not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update heartbeat",
        ),
    }
}

#[cfg(test)]
mod location_tests;
