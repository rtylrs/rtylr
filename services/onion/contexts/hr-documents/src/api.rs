use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{DateTime, NaiveDate, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::{Deserialize, Deserializer, Serialize};
use voxie_contracts::contracts::hr::document::v1::types::{
    CreateDocumentRequest, CreateDocumentResponse, DeleteDocumentRequest, DeleteDocumentResponse,
    Document, EmployeeDocumentPayload, ListDocumentsResponse,
};

use crate::application::DocumentsService;
use crate::domain::{
    Document as DomainDocument, DocumentError, DocumentInput, DocumentReader,
    LegacyCreateDocumentParams, LegacyDocumentError, LegacyDocumentRecord,
};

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
        .route(
            "/hr/documents",
            get(legacy_list_documents).post(legacy_upload_document),
        )
        .route(
            "/hr/documents/expiring",
            get(legacy_list_expiring_documents),
        )
        .route(
            "/hr/documents/{id}",
            get(legacy_get_document).delete(legacy_delete_document),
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

/// Whoever may see personal details in HR sees every document. Everyone else
/// who may open HR sees their own.
fn document_reader(auth_user: &AuthUser) -> Result<DocumentReader, Response> {
    require_document_permission(auth_user, "hr:employees:view")?;
    if ["hr:employees:manage", "hr:employees:sensitive_view"]
        .iter()
        .any(|permission| auth_user.has_app_permission(APP_HR, permission))
    {
        return Ok(DocumentReader::Everyone);
    }
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(DocumentReader::Own {
        user_id: auth_user.user_id,
    })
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
    let reader = match document_reader(&auth_user) {
        Ok(reader) => reader,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list_paginated(business_id, reader, 100, 0).await {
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

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Default, Deserialize)]
struct LegacyUploadDocumentRequest {
    #[serde(default, deserialize_with = "null_default")]
    employee_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    document_type: String,
    #[serde(default, deserialize_with = "null_default")]
    title: String,
    #[serde(default, deserialize_with = "null_default")]
    storage_mode: String,
    #[serde(default, deserialize_with = "null_default")]
    file_url: String,
    #[serde(default, deserialize_with = "null_default")]
    external_url: String,
    #[serde(default)]
    expiry_date: Option<String>,
}

#[derive(Serialize)]
struct LegacyDocumentResponse {
    id: i64,
    staff_id: i64,
    staff_name: String,
    name: String,
    #[serde(rename = "type")]
    document_type: String,
    uploaded_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    expires_at: String,
    size_kb: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    url: String,
}

#[derive(Serialize)]
struct LegacyDocumentPage {
    documents: Vec<EmployeeDocumentPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct LegacyDocumentResponseEnvelope {
    document: EmployeeDocumentPayload,
}

#[derive(Serialize)]
struct LegacyDeleteDocumentResponse {
    success: bool,
}

fn legacy_document_type(document_type: &str) -> String {
    match document_type.trim().to_lowercase().as_str() {
        "contract" => "Contract",
        "tax_form" | "w4" => "W4",
        "id_card" | "i-9" => "I-9",
        "nda" => "NDA",
        "offer_letter" | "offer letter" => "Offer Letter",
        _ => "Other",
    }
    .to_string()
}

fn format_uploaded_at(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        None => String::new(),
        Some(time) if time.and_utc().timestamp() == -62_135_596_800 => String::new(),
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
    }
}

fn legacy_view(record: LegacyDocumentRecord) -> LegacyDocumentResponse {
    let expires_at = record
        .expiry_date
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let url = if record.external_url.is_empty() {
        record.file_url
    } else {
        record.external_url
    };
    LegacyDocumentResponse {
        id: record.id,
        staff_id: record.employee_id,
        staff_name: record.employee_name,
        name: record.title,
        document_type: legacy_document_type(&record.document_type),
        uploaded_at: format_uploaded_at(record.created_at),
        expires_at,
        size_kb: 0,
        url,
    }
}

fn unix_time(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn legacy_payload(record: LegacyDocumentRecord) -> EmployeeDocumentPayload {
    let file_url = if record.storage_mode == "linked" {
        record.external_url
    } else {
        record.file_url
    };
    EmployeeDocumentPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        document_type: record.document_type,
        name: record.title,
        storage_mode: record.storage_mode,
        file_url,
        expiry_date: record
            .expiry_date
            .map(|date| date.format("%Y-%m-%d").to_string()),
        uploaded_by: record.uploaded_by,
        uploaded_at: unix_time(record.created_at),
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn parse_legacy_expiry_date(value: &str) -> Option<NaiveDate> {
    let trimmed = value.trim();
    if let Ok(date) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Some(date);
    }
    DateTime::parse_from_rfc3339(trimmed)
        .ok()
        .map(|value| value.with_timezone(&Utc).date_naive())
}

fn parse_legacy_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>()
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid document id"))
}

async fn legacy_list_documents(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let reader = match document_reader(&auth_user) {
        Ok(reader) => reader,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let employee_id = match parse_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if employee_id < 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "employee_id must be positive or zero",
        );
    }
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    let (docs, total) = match service
        .list_legacy_documents(business_id, reader, employee_id, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list documents",
            )
        }
    };
    if employee_id == 0 {
        return json_response(
            StatusCode::OK,
            &docs.into_iter().map(legacy_view).collect::<Vec<_>>(),
        );
    }
    json_response(
        StatusCode::OK,
        &LegacyDocumentPage {
            documents: docs.into_iter().map(legacy_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

async fn legacy_list_expiring_documents(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let reader = match document_reader(&auth_user) {
        Ok(reader) => reader,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut days = match parse_query_i32(raw_query.as_deref(), "days") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if days == 0 {
        days = 30;
    }
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    let (docs, _) = match service
        .list_expiring_legacy_documents(business_id, reader, days, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list expiring documents",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &docs.into_iter().map(legacy_view).collect::<Vec<_>>(),
    )
}

async fn legacy_get_document(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let reader = match document_reader(&auth_user) {
        Ok(reader) => reader,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let document = match service.get_legacy_document(business_id, reader, id).await {
        Ok(value) => value,
        Err(LegacyDocumentError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Document not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get document",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyDocumentResponseEnvelope {
            document: legacy_payload(document),
        },
    )
}

async fn legacy_upload_document(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUploadDocumentRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.employee_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if req.title.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "title is required");
    }
    if req.storage_mode.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "storage_mode is required");
    }
    if let Some(expiry) = &req.expiry_date {
        if parse_legacy_expiry_date(expiry).is_none() {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "expiry_date must be a valid date",
            );
        }
    }
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if let Err(response) = require_document_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let mut file_url = req.file_url.trim().to_string();
    let mut external_url = req.external_url.trim().to_string();
    if req.storage_mode == "linked" {
        if external_url.is_empty() {
            external_url = file_url.clone();
        }
        file_url.clear();
    }
    let expiry_date = match &req.expiry_date {
        Some(value) => match parse_legacy_expiry_date(value) {
            Some(date) => Some(date),
            None => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "expiry_date must be a valid date",
                )
            }
        },
        None => None,
    };
    let document = match service
        .upload_legacy_document(
            business_id,
            &LegacyCreateDocumentParams {
                employee_id: req.employee_id,
                document_type: req.document_type,
                title: req.title,
                storage_mode: req.storage_mode,
                file_url,
                external_url,
                expiry_date,
                uploaded_by: auth_user.user_id,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(LegacyDocumentError::StorageModeInvalid) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "storage_mode must be 'stored' or 'linked'; stored requires file_url, linked requires external_url",
            )
        }
        Err(LegacyDocumentError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to upload document",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyDocumentResponseEnvelope {
            document: legacy_payload(document),
        },
    )
}

async fn legacy_delete_document(
    State(service): State<Arc<DocumentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if let Err(response) = require_document_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.delete_legacy_document(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &LegacyDeleteDocumentResponse { success: true },
        ),
        Err(LegacyDocumentError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Document not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete document",
        ),
    }
}
