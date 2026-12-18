use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::combo::v1::types::{
    Combo, CreateComboRequest, CreateComboResponse, DeleteComboRequest, DeleteComboResponse,
    ListCombosRequest, ListCombosResponse, UpdateComboBody, UpdateComboRequest,
    UpdateComboResponse,
};

use crate::application::CombosService;
use crate::domain::{Combo as DomainCombo, ComboError, ComboInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<CombosService>) -> Router {
    Router::new()
        .route("/pos/combo/v1/combos", get(list_combos).post(create_combo))
        .route(
            "/pos/combo/v1/combos/{id}",
            axum::routing::put(update_combo).delete(delete_combo),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn combo_payload(combo: DomainCombo) -> Combo {
    Combo {
        id: combo.id,
        owner_id: combo.owner_id,
        name: combo.name,
        description: combo.description,
        price: combo.price,
        items: combo.items,
        is_active: combo.is_active,
        created_at: format_time(combo.created_at),
        updated_at: format_time(combo.updated_at),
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

async fn resolve_business(service: &CombosService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_combos(
    State(service): State<Arc<CombosService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListCombosRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list combos",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListCombosResponse {
            combos: items.into_iter().map(combo_payload).collect(),
        },
    )
}

async fn create_combo(
    State(service): State<Arc<CombosService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateComboRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.description.is_empty() {
        violations.push("description is required".to_string());
    }
    if req.price < 0.0 {
        violations.push("price must be greater than or equal to 0".to_string());
    }
    if req.items.is_empty() {
        violations.push("items is required".to_string());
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
    if req.price < 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Price must be zero or greater");
    }
    let id = match service
        .create(
            auth_user.user_id,
            business_id,
            &ComboInput {
                name,
                description: req.description,
                price: req.price,
                items: req.items,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create combo",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateComboResponse {
            combo_id: id,
            message: "Combo created successfully".to_string(),
        },
    )
}

async fn update_combo(
    State(service): State<Arc<CombosService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateComboBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateComboBody>(&bytes) {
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
    let req = UpdateComboRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if body.description.is_empty() {
            body_violations.push("description is required");
        }
        if body.price < 0.0 {
            body_violations.push("price must be greater than or equal to 0");
        }
        if body.items.is_empty() {
            body_violations.push("items is required");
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
    if body.price < 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Price must be zero or greater");
    }
    match service
        .update(
            business_id,
            req.id,
            &ComboInput {
                name,
                description: body.description,
                price: body.price,
                items: body.items,
                is_active: body.is_active,
            },
        )
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateComboResponse {
                message: "Combo updated successfully".to_string(),
            },
        ),
        Err(ComboError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Combo not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update combo")
        }
    }
}

async fn delete_combo(
    State(service): State<Arc<CombosService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteComboRequest { id };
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
            &DeleteComboResponse {
                message: "Combo deleted successfully".to_string(),
            },
        ),
        Err(ComboError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Combo not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete combo")
        }
    }
}
