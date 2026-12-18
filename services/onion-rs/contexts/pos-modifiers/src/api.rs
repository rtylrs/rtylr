use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::modifier::v1::types::{
    CreateModifierRequest, CreateModifierResponse, DeleteModifierRequest, DeleteModifierResponse,
    ListModifiersRequest, ListModifiersResponse, Modifier, UpdateModifierBody,
    UpdateModifierRequest, UpdateModifierResponse,
};

use crate::application::ModifiersService;
use crate::domain::{ModifierError, ModifierInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<ModifiersService>) -> Router {
    Router::new()
        .route(
            "/pos/modifier/v1/modifiers",
            get(list_modifiers).post(create_modifier),
        )
        .route(
            "/pos/modifier/v1/modifiers/{id}",
            axum::routing::put(update_modifier).delete(delete_modifier),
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
    service: &ModifiersService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_modifiers(
    State(service): State<Arc<ModifiersService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListModifiersRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let modifiers = match service.list(business_id).await {
        Ok(modifiers) => modifiers,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list modifiers",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListModifiersResponse {
            modifiers: modifiers
                .into_iter()
                .map(|modifier| Modifier {
                    id: modifier.id,
                    owner_id: modifier.owner_id,
                    name: modifier.name,
                    price_delta: modifier.price_delta_cents as f64 / 100.0,
                    group_name: modifier.group_name,
                    is_required: modifier.is_required,
                    created_at: format_time(modifier.created_at),
                    updated_at: format_time(modifier.updated_at),
                })
                .collect(),
        },
    )
}

async fn create_modifier(
    State(service): State<Arc<ModifiersService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateModifierRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.price_delta < 0.0 {
        violations.push("price_delta must be greater than or equal to 0".to_string());
    }
    if req.group_name.is_empty() {
        violations.push("group_name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let id = match service
        .create(
            auth_user.user_id,
            business_id,
            &ModifierInput {
                name,
                price_delta: req.price_delta,
                group_name: req.group_name,
                is_required: req.is_required,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create modifier",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateModifierResponse {
            modifier_id: id,
            message: "Modifier created successfully".to_string(),
        },
    )
}

async fn update_modifier(
    State(service): State<Arc<ModifiersService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateModifierBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateModifierBody>(&bytes) {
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
    let req = UpdateModifierRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if body.price_delta < 0.0 {
            body_violations.push("price_delta must be greater than or equal to 0");
        }
        if body.group_name.is_empty() {
            body_violations.push("group_name is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let body = req.body.unwrap_or_default();
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    match service
        .update(
            business_id,
            req.id,
            &ModifierInput {
                name,
                price_delta: body.price_delta,
                group_name: body.group_name,
                is_required: body.is_required,
            },
        )
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateModifierResponse {
                message: "Modifier updated successfully".to_string(),
            },
        ),
        Err(ModifierError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Modifier not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update modifier",
        ),
    }
}

async fn delete_modifier(
    State(service): State<Arc<ModifiersService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteModifierRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete(business_id, req.id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteModifierResponse {
                message: "Modifier deleted successfully".to_string(),
            },
        ),
        Err(ModifierError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Modifier not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete modifier",
        ),
    }
}
