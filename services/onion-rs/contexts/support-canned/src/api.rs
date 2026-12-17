use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::support::canned::v1::types::{
    CannedResponse, CreateCannedResponseRequest, CreateCannedResponseResponse,
    DeleteCannedResponseResponse, ListCannedResponsesRequest, ListCannedResponsesResponse,
    UpdateCannedResponseRequest, UpdateCannedResponseResponse,
};

use crate::application::SupportCannedService;
use crate::domain::{CannedResponse as DomainCannedResponse, CannedResponseInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<SupportCannedService>) -> Router {
    Router::new()
        .route(
            "/support/canned/v1/canned-responses",
            get(list_canned_responses).post(create_canned_response),
        )
        .route(
            "/support/canned/v1/canned-responses/{id}",
            axum::routing::put(update_canned_response).delete(delete_canned_response),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn canned_response_payload(item: DomainCannedResponse) -> CannedResponse {
    CannedResponse {
        id: item.id,
        business_id: item.business_id,
        name: item.name,
        body: item.body,
        category: item.category,
        shortcut: item.shortcut,
        created_at: format_time(item.created_at),
    }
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

fn business_id(auth_user: &AuthUser) -> Result<i64, Response> {
    Ok(auth_user.business_id)
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_canned_responses(
    State(service): State<Arc<SupportCannedService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListCannedResponsesRequest::default();
    let business_id = match business_id(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list canned responses",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListCannedResponsesResponse {
            canned_responses: items.into_iter().map(canned_response_payload).collect(),
        },
    )
}

async fn create_canned_response(
    State(service): State<Arc<SupportCannedService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateCannedResponseRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.body.is_empty() {
        violations.push("body is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if req.body.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Body is required");
    }
    let business_id = match business_id(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(&CannedResponseInput {
            business_id,
            name: req.name,
            body: req.body,
            category: req.category,
            shortcut: req.shortcut,
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create canned response",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateCannedResponseResponse {
            canned_response_id: id,
            message: "Canned response created".to_string(),
        },
    )
}

async fn update_canned_response(
    State(service): State<Arc<SupportCannedService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateCannedResponseRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match business_id(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .update(
            business_id,
            req.id,
            &CannedResponseInput {
                business_id,
                name: req.name,
                body: req.body,
                category: req.category,
                shortcut: req.shortcut,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update canned response",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateCannedResponseResponse {
            message: "Canned response updated".to_string(),
        },
    )
}

async fn delete_canned_response(
    State(service): State<Arc<SupportCannedService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match business_id(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete(business_id, id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete canned response",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteCannedResponseResponse {
            message: "Canned response deleted".to_string(),
        },
    )
}
