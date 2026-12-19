use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_CRM;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::crm::segment::v1::types::{
    CreateSegmentRequest, CreateSegmentResponse, DeleteSegmentResponse,
    GetSegmentCustomersResponse, GetSegmentDetailResponse, ListSegmentsResponse, Segment,
    UpdateSegmentBody, UpdateSegmentRequest, UpdateSegmentResponse,
};

use crate::application::SegmentsService;
use crate::domain::{SegmentCustomer, SegmentError, SegmentInput, SegmentUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
mod legacy;

pub fn router(service: Arc<SegmentsService>) -> Router {
    Router::new()
        .route(
            "/crm/segments",
            get(legacy::list)
                .post(legacy::save::<false>)
                .put(legacy::save::<true>)
                .delete(legacy::remove),
        )
        .route("/crm/segments/detail", get(legacy::detail))
        .route("/crm/segments/customers", get(legacy::customers))
        .route(
            "/crm/segment/v1/segments",
            get(list_segments).post(create_segment),
        )
        .route(
            "/crm/segment/v1/segments/{id}",
            get(get_segment_detail)
                .put(update_segment)
                .delete(delete_segment),
        )
        .route(
            "/crm/segment/v1/segments/{segment_id}/customers",
            get(get_segment_customers),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn zero_naive() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn format_time(value: Option<NaiveDateTime>) -> String {
    match value {
        Some(time) if time != zero_naive() => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        _ => String::new(),
    }
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct JsonSegment {
    id: String,
    owner_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    filters: String,
    customer_count: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_calculated_at: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

fn go_segment(segment: &Segment) -> JsonSegment {
    JsonSegment {
        id: segment.id.to_string(),
        owner_id: segment.owner_id.to_string(),
        name: segment.name.clone(),
        description: segment.description.clone(),
        filters: segment.filters.clone(),
        customer_count: segment.customer_count.to_string(),
        last_calculated_at: segment.last_calculated_at.clone(),
        created_at: segment.created_at.clone(),
        updated_at: segment.updated_at.clone(),
    }
}

#[derive(Serialize)]
struct JsonCustomer {
    id: String,
    owner_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    first_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    last_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    email: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    phone: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    date_of_birth: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    gender: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    address: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    city: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    country: String,
    loyalty_points: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    total_spent: f64,
    visit_count: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_visit_at: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    loyalty_tier: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

fn go_customer(
    customer: &voxie_contracts::contracts::crm::customer::v1::types::Customer,
) -> JsonCustomer {
    JsonCustomer {
        id: customer.id.to_string(),
        owner_id: customer.owner_id.to_string(),
        first_name: customer.first_name.clone(),
        last_name: customer.last_name.clone(),
        email: customer.email.clone(),
        phone: customer.phone.clone(),
        date_of_birth: customer.date_of_birth.clone(),
        gender: customer.gender.clone(),
        address: customer.address.clone(),
        city: customer.city.clone(),
        country: customer.country.clone(),
        loyalty_points: customer.loyalty_points.to_string(),
        total_spent: customer.total_spent,
        visit_count: customer.visit_count.to_string(),
        last_visit_at: customer.last_visit_at.clone(),
        loyalty_tier: customer.loyalty_tier.clone(),
        tags: customer.tags.clone(),
        notes: customer.notes.clone(),
        is_active: customer.is_active,
        created_at: customer.created_at.clone(),
        updated_at: customer.updated_at.clone(),
    }
}

#[derive(Serialize)]
struct JsonListSegmentsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    segments: Vec<JsonSegment>,
}

#[derive(Serialize)]
struct JsonGetSegmentDetailResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    segment: Option<JsonSegment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    customers: Vec<JsonCustomer>,
}

#[derive(Serialize)]
struct JsonGetSegmentCustomersResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    customers: Vec<JsonCustomer>,
    total: String,
    page: String,
    page_size: String,
}

fn segment_payload(segment: crate::domain::Segment) -> Segment {
    let filters = if segment.filters.is_empty() {
        "{}".to_string()
    } else {
        String::from_utf8_lossy(&segment.filters).into_owned()
    };
    Segment {
        id: segment.id,
        owner_id: segment.owner_id,
        name: segment.name,
        description: segment.description,
        filters,
        customer_count: segment.customer_count,
        last_calculated_at: None,
        created_at: format_time(segment.created_at),
        updated_at: format_time(segment.updated_at),
    }
}

fn customer_payload(
    item: SegmentCustomer,
) -> voxie_contracts::contracts::crm::customer::v1::types::Customer {
    voxie_contracts::contracts::crm::customer::v1::types::Customer {
        id: item.id,
        owner_id: item.owner_id,
        first_name: item.first_name,
        last_name: item.last_name,
        email: item.email,
        phone: item.phone,
        date_of_birth: item.date_of_birth,
        gender: item.gender,
        address: item.address,
        city: item.city,
        country: item.country,
        loyalty_points: item.loyalty_points,
        total_spent: item.total_spent,
        visit_count: item.visit_count,
        last_visit_at: item.last_visit_at.map(|time| format_time(Some(time))),
        loyalty_tier: item.loyalty_tier,
        tags: item.tags,
        notes: item.notes,
        consent: Default::default(),
        is_active: item.is_active,
        created_at: format_time(item.created_at),
        updated_at: format_time(item.updated_at),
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

fn decode_optional_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<Box<T>>, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if trimmed.is_none() {
        return Ok(None);
    }
    serde_json::from_slice::<Option<Box<T>>>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_i64(raw: &str, field: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {field}: must be an integer"),
        )
    })
}

fn parse_optional_query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

fn filters_bytes(value: &str) -> Vec<u8> {
    if value.is_empty() {
        b"{}".to_vec()
    } else {
        value.as_bytes().to_vec()
    }
}

fn require_segment_manager(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    if auth_user.is_business_admin() || auth_user.has_app_permission(APP_CRM, "crm:segments:manage")
    {
        Ok(())
    } else {
        Err(permission_denied())
    }
}

async fn resolve_identity(
    service: &SegmentsService,
    auth_user: &AuthUser,
) -> Result<(i64, i64), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    let business_id = service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())?;
    Ok((business_id, auth_user.user_id))
}

async fn list_segments(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list segments",
            )
        }
    };
    let response = ListSegmentsResponse {
        segments: items.into_iter().map(segment_payload).collect(),
    };
    let payload = JsonListSegmentsResponse {
        segments: response.segments.iter().map(go_segment).collect(),
    };
    json_response(StatusCode::OK, &payload)
}

async fn create_segment(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateSegmentRequest = match decode_json(&bytes) {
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
    if req.filters.is_empty() {
        violations.push("filters is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if let Err(response) = require_segment_manager(&auth_user) {
        return response;
    }
    let (business_id, owner_id) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let id = match service
        .create(&SegmentInput {
            owner_id,
            business_id,
            name: req.name,
            description: req.description,
            filters: filters_bytes(&req.filters),
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create segment",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateSegmentResponse {
            segment_id: id,
            message: "Segment created successfully".to_string(),
        },
    )
}

async fn update_segment(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body = match decode_optional_body::<UpdateSegmentBody>(&bytes) {
        Ok(body) => body,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateSegmentRequest { id, body };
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
        if body.filters.is_empty() {
            body_violations.push("filters is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_segment_manager(&auth_user) {
        return response;
    }
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    };
    if body.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let (business_id, owner_id) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    match service
        .update(&SegmentUpdateInput {
            id: req.id,
            owner_id,
            business_id,
            name: body.name,
            description: body.description,
            filters: filters_bytes(&body.filters),
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateSegmentResponse {
                message: "Segment updated successfully".to_string(),
            },
        ),
        Err(SegmentError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Segment not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update segment",
        ),
    }
}

async fn delete_segment(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if let Err(response) = require_segment_manager(&auth_user) {
        return response;
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    match service.delete(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteSegmentResponse {
                message: "Segment deleted successfully".to_string(),
            },
        ),
        Err(SegmentError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Segment not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete segment",
        ),
    }
}

async fn get_segment_detail(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let detail = match service.get_detail(business_id, id).await {
        Ok(detail) => detail,
        Err(SegmentError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Segment not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get segment detail",
            )
        }
    };
    let response = GetSegmentDetailResponse {
        segment: Some(Box::new(segment_payload(detail.segment))),
        customers: detail.customers.into_iter().map(customer_payload).collect(),
    };
    let payload = JsonGetSegmentDetailResponse {
        segment: response.segment.as_deref().map(go_segment),
        customers: response.customers.iter().map(go_customer).collect(),
    };
    json_response(StatusCode::OK, &payload)
}

async fn get_segment_customers(
    State(service): State<Arc<SegmentsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_segment_id): Path<String>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let segment_id = match parse_path_i64(&raw_segment_id, "segment_id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match parse_optional_query_i64(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let page_size = match parse_optional_query_i64(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if segment_id <= 0 {
        violations.push("segment_id must be greater than 0".to_string());
    }
    match page {
        None => violations.push("page is required".to_string()),
        Some(value) if value <= 0 => violations.push("page must be greater than 0".to_string()),
        Some(_) => {}
    }
    match page_size {
        None => violations.push("page_size is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("page_size must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(identity) => identity,
        Err(response) => return response,
    };
    let page_value = page.unwrap_or(0);
    let page_size_value = page_size.unwrap_or(0);
    let (items, total) = match service
        .get_customers(business_id, segment_id, page_value, page_size_value)
        .await
    {
        Ok(result) => result,
        Err(SegmentError::NotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Segment not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get segment customers",
            )
        }
    };
    let response = GetSegmentCustomersResponse {
        customers: items.into_iter().map(customer_payload).collect(),
        total,
        page: page_value,
        page_size: page_size_value,
    };
    let payload = JsonGetSegmentCustomersResponse {
        customers: response.customers.iter().map(go_customer).collect(),
        total: response.total.to_string(),
        page: response.page.to_string(),
        page_size: response.page_size.to_string(),
    };
    json_response(StatusCode::OK, &payload)
}
