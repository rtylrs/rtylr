use std::sync::{Arc, OnceLock};

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_ERP;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, validation_error_response,
};
use regex::Regex;
use serde::Serialize;
use voxie_contracts::contracts::erp::supplier::v1::types::{
    CreateSupplierRequest, DeleteSupplierRequest, UpdateSupplierBody, UpdateSupplierRequest,
};

use crate::application::SupplierService;
use crate::domain::{Supplier, SupplierInput, SUPPLIER_NOT_FOUND};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW_PERMISSION: &str = "erp:suppliers:view";
const CREATE_PERMISSION: &str = "erp:suppliers:create";
const EDIT_PERMISSION: &str = "erp:suppliers:edit";

pub fn router(service: Arc<SupplierService>) -> Router {
    Router::new()
        .route(
            "/erp/supplier/v1/suppliers",
            get(list_suppliers).post(create_supplier),
        )
        .route(
            "/erp/supplier/v1/suppliers/{id}",
            axum::routing::put(update_supplier).delete(delete_supplier),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct SupplierOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    email: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    phone: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    address: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    city: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    country: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    tax_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    payment_terms: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<Supplier> for SupplierOutput {
    fn from(supplier: Supplier) -> Self {
        Self {
            id: supplier.id,
            owner_id: supplier.owner_id,
            name: supplier.name,
            email: supplier.email,
            phone: supplier.phone,
            address: supplier.address,
            city: supplier.city,
            country: supplier.country,
            tax_id: supplier.tax_id,
            payment_terms: supplier.payment_terms,
            notes: supplier.notes,
            is_active: supplier.is_active,
            created_at: format_time(supplier.created_at),
            updated_at: format_time(supplier.updated_at),
        }
    }
}

#[derive(Serialize)]
struct ListSuppliersOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    suppliers: Vec<SupplierOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i32")]
    page: i32,
    #[serde(skip_serializing_if = "is_zero_i32")]
    page_size: i32,
}

#[derive(Serialize)]
struct CreateSupplierOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    supplier_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) {
        return Ok(T::default());
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Ok(T::default()),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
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

async fn resolve_business(
    service: &SupplierService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn valid_email(value: &str) -> bool {
    static EMAIL_PATTERN: OnceLock<Regex> = OnceLock::new();
    EMAIL_PATTERN
        .get_or_init(|| Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").expect("valid email regex"))
        .is_match(value)
}

fn supplier_body_violations(name: &str, email: &str, city: &str, country: &str) -> Vec<String> {
    let mut violations = Vec::new();
    if name.is_empty() {
        violations.push("name is required".to_string());
    }
    if email.is_empty() {
        violations.push("email is required".to_string());
    }
    if !email.is_empty() && !valid_email(email) {
        violations.push("email must be a valid email".to_string());
    }
    if city.is_empty() {
        violations.push("city is required".to_string());
    }
    if country.is_empty() {
        violations.push("country is required".to_string());
    }
    violations
}

fn validate_create_supplier(req: &CreateSupplierRequest) -> Vec<String> {
    supplier_body_violations(&req.name, &req.email, &req.city, &req.country)
}

fn validate_update_body(body: &UpdateSupplierBody) -> Vec<String> {
    supplier_body_violations(&body.name, &body.email, &body.city, &body.country)
}

fn validate_update_supplier(req: &UpdateSupplierRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let body_violations = validate_update_body(body);
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    violations
}

fn supplier_input_from_create(req: &CreateSupplierRequest) -> SupplierInput {
    SupplierInput {
        name: req.name.trim().to_string(),
        email: req.email.clone(),
        phone: req.phone.clone(),
        address: req.address.clone(),
        city: req.city.clone(),
        country: req.country.clone(),
        tax_id: req.tax_id.clone(),
        payment_terms: req.payment_terms.clone(),
        notes: req.notes.clone(),
        is_active: req.is_active,
    }
}

fn supplier_input_from_update(body: &UpdateSupplierBody) -> SupplierInput {
    SupplierInput {
        name: body.name.trim().to_string(),
        email: body.email.clone(),
        phone: body.phone.clone(),
        address: body.address.clone(),
        city: body.city.clone(),
        country: body.country.clone(),
        tax_id: body.tax_id.clone(),
        payment_terms: body.payment_terms.clone(),
        notes: body.notes.clone(),
        is_active: body.is_active,
    }
}

async fn list_suppliers(
    State(service): State<Arc<SupplierService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !auth_user.has_app_permission(APP_ERP, VIEW_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = if page <= 0 { 1 } else { page };
    let page_size = if page_size <= 0 {
        50
    } else if page_size > 500 {
        500
    } else {
        page_size
    };
    let (suppliers, has_more) = match service
        .list_suppliers(business_id, i64::from(page), i64::from(page_size))
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list suppliers",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListSuppliersOutput {
            suppliers: suppliers.into_iter().map(SupplierOutput::from).collect(),
            has_more,
            page,
            page_size,
        },
    )
}

async fn create_supplier(
    State(service): State<Arc<SupplierService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateSupplierRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_supplier(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, CREATE_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create_supplier(business_id, &supplier_input_from_create(&req))
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create supplier",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateSupplierOutput {
            supplier_id: id,
            message: "Supplier created successfully".to_string(),
        },
    )
}

async fn update_supplier(
    State(service): State<Arc<SupplierService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateSupplierRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let violations = validate_update_supplier(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, EDIT_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Supplier body is required");
    };
    if let Err(error) = service
        .update_supplier(business_id, req.id, &supplier_input_from_update(&body))
        .await
    {
        if error == SUPPLIER_NOT_FOUND {
            return onekit_error_response(StatusCode::NOT_FOUND, "Supplier not found");
        }
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update supplier",
        );
    }
    json_response(
        StatusCode::OK,
        &MessageOutput {
            message: "Supplier updated successfully".to_string(),
        },
    )
}

async fn delete_supplier(
    State(service): State<Arc<SupplierService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteSupplierRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if !auth_user.has_app_permission(APP_ERP, EDIT_PERMISSION) {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.delete_supplier(business_id, req.id).await {
        if error == SUPPLIER_NOT_FOUND {
            return onekit_error_response(StatusCode::NOT_FOUND, "Supplier not found");
        }
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update supplier",
        );
    }
    json_response(
        StatusCode::OK,
        &MessageOutput {
            message: "Supplier deleted successfully".to_string(),
        },
    )
}
