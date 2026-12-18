use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::document::v1::types::{
    CreateDocumentRequest, CreateDocumentResponse, DeleteDocumentRequest, DeleteDocumentResponse,
    Document, ListDocumentsRequest, ListDocumentsResponse,
};

use crate::application::DocumentsService;
use crate::domain::{Document as DomainDocument, DocumentError, DocumentInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<DocumentsService>) -> Router {
    Router::new()
        .route(
            "/hr/document/v1/documents",
            get(list_documents).post(create_document),
        )
        .route(
            "/hr/document/v1/documents/{id}",
            axum::routing::delete(delete_document),
        )
        .with_state(service)
}

fn require_document_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    if auth_user.has_app_permission(APP_HR, permission) && auth_user.has_any_app_scope(APP_HR) {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

async fn resolve_business(
    service: &DocumentsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn document_payload(document: DomainDocument) -> Document {
    Document {
        id: document.id,
        owner_id: document.owner_id,
        staff_id: document.staff_id,
        name: document.name,
        r#type: document.document_type,
        file_url: document.file_url,
        expiry_date: document.expiry_date,
        created_at: format_time(document.created_at),
    }
}

fn is_valid_expiry_date(value: &str) -> bool {
    if chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok() {
        return true;
    }
    if chrono::DateTime::parse_from_rfc3339(value).is_ok() {
        return true;
    }
    chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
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

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_documents(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListDocumentsRequest::default();
    if let Err(response) = require_document_permission(&auth_user, "hr:employees:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list_paginated(business_id, 100, 0).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list documents",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListDocumentsResponse {
            documents: items.into_iter().map(document_payload).collect(),
        },
    )
}

async fn create_document(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateDocumentRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    if let Err(response) = require_document_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    if req.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    if req.staff_id < 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "staff_id must be positive or zero");
    }
    if !req.expiry_date.is_empty() && !is_valid_expiry_date(&req.expiry_date) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "expiry_date is not a valid date");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &DocumentInput {
                staff_id: req.staff_id,
                name: req.name,
                document_type: req.r#type,
                file_url: req.file_url,
                expiry_date: req.expiry_date,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(DocumentError::StaffNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Staff member not found in this business",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create document",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateDocumentResponse {
            id,
            message: "Document created successfully".to_string(),
        },
    )
}

async fn delete_document(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteDocumentRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if let Err(response) = require_document_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete(business_id, req.id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteDocumentResponse {
                message: "Document deleted successfully".to_string(),
            },
        ),
        Err(DocumentError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Document not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete document",
        ),
    }
}
