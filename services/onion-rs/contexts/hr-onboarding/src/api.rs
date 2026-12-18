use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::hr::onboarding::v1::types::{
    AddItemToChecklistTemplateRequest, AddItemToChecklistTemplateResponse, ChecklistItemPayload,
    ChecklistTemplatePayload, CompleteChecklistItemRequest, CompleteChecklistItemResponse,
    CreateChecklistTemplateRequest, CreateChecklistTemplateResponse, EmployeeChecklistItemPayload,
    EmployeeChecklistPayload, GetEmployeeChecklistRequest, GetEmployeeChecklistResponse,
    ListChecklistTemplatesRequest, ListChecklistTemplatesResponse, ListEmployeeChecklistsRequest,
    ListEmployeeChecklistsResponse, TriggerChecklistRequest, TriggerChecklistResponse,
    UpdateChecklistTemplateBody, UpdateChecklistTemplateRequest, UpdateChecklistTemplateResponse,
};

use crate::application::{has_onboarding_manage_permission, OnboardingService};
use crate::domain::{
    is_valid_trigger_type, validate_attachment_url, ChecklistItemRecord, ChecklistTemplateRecord,
    CreateTemplateItemParams, CreateTemplateParams, EmployeeChecklistItemRecord,
    EmployeeChecklistRecord, ListEmployeeChecklistsParams, ListTemplatesParams, OnboardingError,
    UpdateTemplateParams,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<OnboardingService>) -> Router {
    Router::new()
        .route(
            "/hr/onboarding/v1/templates",
            get(list_templates).post(create_template),
        )
        .route(
            "/hr/onboarding/v1/templates/{role_id}",
            axum::routing::put(update_template),
        )
        .route(
            "/hr/onboarding/v1/templates/{role_id}/items",
            axum::routing::post(add_item_to_template),
        )
        .route(
            "/hr/onboarding/v1/checklists",
            get(list_employee_checklists),
        )
        .route(
            "/hr/onboarding/v1/employees/{employee_id}",
            get(get_employee_checklist),
        )
        .route(
            "/hr/onboarding/v1/checklists/trigger",
            axum::routing::post(trigger_checklist),
        )
        .route(
            "/hr/onboarding/v1/checklists/items/complete",
            axum::routing::post(complete_checklist_item),
        )
        .route(
            "/hr/onboarding/checklists/{id}",
            get(get_employee_checklist_legacy),
        )
        .route(
            "/hr/onboarding/checklists/items/{id}/complete",
            axum::routing::post(complete_checklist_item_legacy),
        )
        .with_state(service)
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn zero_naive() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .unwrap_or_default()
}

fn unix_time(value: Option<NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn nonzero_i32(value: i32) -> Option<i32> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

fn nonzero_i64(value: i64) -> Option<i64> {
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

#[derive(Serialize)]
struct JsonChecklistItem {
    id: String,
    owner_id: String,
    template_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    assignee_role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_offset_days: Option<i32>,
    #[serde(skip_serializing_if = "is_false")]
    requires_attachment: bool,
    created_at: String,
    updated_at: String,
}

impl From<&ChecklistItemPayload> for JsonChecklistItem {
    fn from(payload: &ChecklistItemPayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            template_id: payload.template_id.to_string(),
            title: payload.title.clone(),
            description: payload.description.clone(),
            assignee_role: payload.assignee_role.clone(),
            due_offset_days: nonzero_i32(payload.due_offset_days),
            requires_attachment: payload.requires_attachment,
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonChecklistTemplate {
    id: String,
    owner_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    trigger_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    role_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<JsonChecklistItem>,
    created_at: String,
    updated_at: String,
}

impl From<&ChecklistTemplatePayload> for JsonChecklistTemplate {
    fn from(payload: &ChecklistTemplatePayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            name: payload.name.clone(),
            trigger_type: payload.trigger_type.clone(),
            role_id: payload.role_id.map(|value| value.to_string()),
            items: payload.items.iter().map(JsonChecklistItem::from).collect(),
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonEmployeeChecklistItem {
    id: String,
    owner_id: String,
    employee_checklist_id: String,
    checklist_item_id: String,
    assigned_to_employee_id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    due_date: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachment_url: Option<String>,
    created_at: String,
    updated_at: String,
}

impl From<&EmployeeChecklistItemPayload> for JsonEmployeeChecklistItem {
    fn from(payload: &EmployeeChecklistItemPayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            employee_checklist_id: payload.employee_checklist_id.to_string(),
            checklist_item_id: payload.checklist_item_id.to_string(),
            assigned_to_employee_id: payload.assigned_to_employee_id.to_string(),
            due_date: payload.due_date.clone(),
            status: payload.status.clone(),
            completed_at: payload.completed_at.map(|value| value.to_string()),
            attachment_url: payload.attachment_url.clone(),
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonEmployeeChecklist {
    id: String,
    owner_id: String,
    employee_id: String,
    template_id: String,
    triggered_at: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<JsonEmployeeChecklistItem>,
    created_at: String,
    updated_at: String,
}

impl From<&EmployeeChecklistPayload> for JsonEmployeeChecklist {
    fn from(payload: &EmployeeChecklistPayload) -> Self {
        Self {
            id: payload.id.to_string(),
            owner_id: payload.owner_id.to_string(),
            employee_id: payload.employee_id.to_string(),
            template_id: payload.template_id.to_string(),
            triggered_at: payload.triggered_at.to_string(),
            items: payload
                .items
                .iter()
                .map(JsonEmployeeChecklistItem::from)
                .collect(),
            created_at: payload.created_at.to_string(),
            updated_at: payload.updated_at.to_string(),
        }
    }
}

#[derive(Serialize)]
struct JsonListChecklistTemplatesResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    templates: Vec<JsonChecklistTemplate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i32>,
}

#[derive(Serialize)]
struct JsonCreateChecklistTemplateResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    template: Option<JsonChecklistTemplate>,
}

#[derive(Serialize)]
struct JsonUpdateChecklistTemplateResponse {
    #[serde(skip_serializing_if = "is_false")]
    success: bool,
}

#[derive(Serialize)]
struct JsonAddItemToChecklistTemplateResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    item: Option<JsonChecklistItem>,
}

#[derive(Serialize)]
struct JsonListEmployeeChecklistsResponse {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    checklists: Vec<JsonEmployeeChecklist>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<i32>,
}

#[derive(Serialize)]
struct JsonGetEmployeeChecklistResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    checklist: Option<JsonEmployeeChecklist>,
}

#[derive(Serialize)]
struct JsonTriggerChecklistResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    checklist: Option<JsonEmployeeChecklist>,
}

#[derive(Serialize)]
struct JsonCompleteChecklistItemResponse {
    #[serde(skip_serializing_if = "is_false")]
    success: bool,
}

fn checklist_item_payload(record: ChecklistItemRecord) -> ChecklistItemPayload {
    ChecklistItemPayload {
        id: record.id,
        owner_id: record.owner_id,
        template_id: record.template_id,
        title: record.title,
        description: record.description,
        assignee_role: record.assignee_role,
        due_offset_days: record.due_offset_days,
        requires_attachment: record.requires_attachment,
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn template_payload(record: ChecklistTemplateRecord) -> ChecklistTemplatePayload {
    ChecklistTemplatePayload {
        id: record.id,
        owner_id: record.owner_id,
        name: record.name,
        trigger_type: record.trigger_type,
        role_id: if record.role_id != 0 {
            Some(record.role_id)
        } else {
            None
        },
        items: record
            .items
            .into_iter()
            .map(checklist_item_payload)
            .collect(),
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn employee_checklist_item_payload(
    record: EmployeeChecklistItemRecord,
) -> EmployeeChecklistItemPayload {
    let completed_at = match record.completed_at {
        Some(time) if time != zero_naive() => Some(time.and_utc().timestamp()),
        _ => None,
    };
    EmployeeChecklistItemPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_checklist_id: record.employee_checklist_id,
        checklist_item_id: record.checklist_item_id,
        assigned_to_employee_id: record.assigned_to_employee_id,
        due_date: record.due_date,
        status: record.status,
        completed_at,
        attachment_url: if record.attachment_url.is_empty() {
            None
        } else {
            Some(record.attachment_url)
        },
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn employee_checklist_payload(record: EmployeeChecklistRecord) -> EmployeeChecklistPayload {
    EmployeeChecklistPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        template_id: record.template_id,
        triggered_at: unix_time(record.triggered_at),
        items: record
            .items
            .into_iter()
            .map(employee_checklist_item_payload)
            .collect(),
        created_at: unix_time(record.created_at),
        updated_at: unix_time(record.updated_at),
    }
}

fn go_list_checklist_templates_response(
    response: &ListChecklistTemplatesResponse,
) -> JsonListChecklistTemplatesResponse {
    JsonListChecklistTemplatesResponse {
        templates: response
            .templates
            .iter()
            .map(JsonChecklistTemplate::from)
            .collect(),
        total: nonzero_i64(response.total),
        limit: nonzero_i32(response.limit),
        offset: nonzero_i32(response.offset),
    }
}

fn go_create_checklist_template_response(
    response: &CreateChecklistTemplateResponse,
) -> JsonCreateChecklistTemplateResponse {
    JsonCreateChecklistTemplateResponse {
        template: response
            .template
            .as_deref()
            .map(JsonChecklistTemplate::from),
    }
}

fn go_update_checklist_template_response(
    response: &UpdateChecklistTemplateResponse,
) -> JsonUpdateChecklistTemplateResponse {
    JsonUpdateChecklistTemplateResponse {
        success: response.success,
    }
}

fn go_add_item_response(
    response: &AddItemToChecklistTemplateResponse,
) -> JsonAddItemToChecklistTemplateResponse {
    JsonAddItemToChecklistTemplateResponse {
        item: response.item.as_deref().map(JsonChecklistItem::from),
    }
}

fn go_list_employee_checklists_response(
    response: &ListEmployeeChecklistsResponse,
) -> JsonListEmployeeChecklistsResponse {
    JsonListEmployeeChecklistsResponse {
        checklists: response
            .checklists
            .iter()
            .map(JsonEmployeeChecklist::from)
            .collect(),
        total: nonzero_i64(response.total),
        limit: nonzero_i32(response.limit),
        offset: nonzero_i32(response.offset),
    }
}

fn go_get_employee_checklist_response(
    response: &GetEmployeeChecklistResponse,
) -> JsonGetEmployeeChecklistResponse {
    JsonGetEmployeeChecklistResponse {
        checklist: response
            .checklist
            .as_deref()
            .map(JsonEmployeeChecklist::from),
    }
}

fn go_trigger_checklist_response(
    response: &TriggerChecklistResponse,
) -> JsonTriggerChecklistResponse {
    JsonTriggerChecklistResponse {
        checklist: response
            .checklist
            .as_deref()
            .map(JsonEmployeeChecklist::from),
    }
}

fn go_complete_checklist_item_response(
    response: &CompleteChecklistItemResponse,
) -> JsonCompleteChecklistItemResponse {
    JsonCompleteChecklistItemResponse {
        success: response.success,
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
) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<T>(bytes)
        .map(Some)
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
    if first_query_value(raw_query, key).is_none() {
        return Ok(None);
    }
    parse_query_i64(raw_query, key).map(Some)
}

fn parse_optional_query_i32(raw_query: Option<&str>, key: &str) -> Result<Option<i32>, Response> {
    if first_query_value(raw_query, key).is_none() {
        return Ok(None);
    }
    parse_query_i32(raw_query, key).map(Some)
}

fn require_authenticated(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

fn require_onboarding_manage_permission(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 || !has_onboarding_manage_permission(auth_user, None) {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    } else {
        Ok(())
    }
}

async fn resolve_business(
    service: &OnboardingService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn validate_create_template_request(req: &CreateChecklistTemplateRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    violations
}

fn validate_update_template_request(
    role_id: i64,
    body: Option<&UpdateChecklistTemplateBody>,
) -> Vec<String> {
    let mut violations = Vec::new();
    if role_id <= 0 {
        violations.push("role_id must be greater than 0".to_string());
    }
    if let Some(body) = body {
        if body.name.is_empty() {
            violations.push("body: name is required".to_string());
        }
    }
    violations
}

fn validate_add_item_request(role_id: i64, req: &AddItemToChecklistTemplateRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if role_id <= 0 {
        violations.push("role_id must be greater than 0".to_string());
    }
    if req.title.is_empty() {
        violations.push("title is required".to_string());
    }
    violations
}

fn validate_employee_checklists_query(employee_id: Option<i64>) -> Vec<String> {
    let mut violations = Vec::new();
    match employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn is_trigger_date_pattern(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

fn validate_trigger_checklist_request(req: &TriggerChecklistRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.employee_id <= 0 {
        violations.push("employee_id must be greater than 0".to_string());
    }
    match req.template_id {
        None => violations.push("template_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("template_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.trigger_date.is_empty() {
        violations.push("trigger_date is required".to_string());
    } else if !is_trigger_date_pattern(&req.trigger_date) {
        violations.push("trigger_date has an invalid format".to_string());
    }
    violations
}

async fn list_templates(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let trigger_type = first_query_value(raw_query.as_deref(), "trigger_type");
    let _ = ListChecklistTemplatesRequest::default();
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (templates, total) = match service
        .list_templates(
            business_id,
            ListTemplatesParams {
                limit: 0,
                offset: 0,
                trigger_type,
            },
        )
        .await
    {
        Ok(result) => result,
        Err(OnboardingError::ChecklistAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list templates",
            )
        }
    };
    let response = ListChecklistTemplatesResponse {
        templates: templates.into_iter().map(template_payload).collect(),
        total,
        limit: 20,
        offset: 0,
    };
    json_response(
        StatusCode::OK,
        &go_list_checklist_templates_response(&response),
    )
}

async fn create_template(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateChecklistTemplateRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_create_template_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    let trigger_type = req.trigger_type.clone().unwrap_or_default();
    if !trigger_type.is_empty() && !is_valid_trigger_type(&trigger_type) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "invalid trigger type");
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_onboarding_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_template(
            &auth_user,
            business_id,
            CreateTemplateParams {
                name: req.name,
                trigger_type,
                role_id: req.role_id.unwrap_or(0),
            },
        )
        .await
    {
        Ok(created) => created,
        Err(OnboardingError::ChecklistAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error @ OnboardingError::EmptyTemplateName)
        | Err(error @ OnboardingError::InvalidTriggerType) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create template",
            )
        }
    };
    let response = CreateChecklistTemplateResponse {
        template: Some(Box::new(template_payload(created))),
    };
    json_response(
        StatusCode::OK,
        &go_create_checklist_template_response(&response),
    )
}

async fn update_template(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_role_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<UpdateChecklistTemplateBody> = match decode_optional_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let role_id = match parse_path_i64(&raw_role_id, "role_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_update_template_request(role_id, body.as_ref());
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let _ = UpdateChecklistTemplateRequest {
        role_id,
        body: body.clone().map(Box::new),
    };

    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    };
    if body.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_onboarding_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .update_template(
            &auth_user,
            business_id,
            role_id,
            UpdateTemplateParams {
                name: body.name,
                trigger_type: body.trigger_type,
                role_id: None,
            },
        )
        .await
    {
        Ok(()) => {
            let response = UpdateChecklistTemplateResponse { success: true };
            json_response(
                StatusCode::OK,
                &go_update_checklist_template_response(&response),
            )
        }
        Err(error @ OnboardingError::ChecklistAccessDenied) => {
            let _ = error;
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(OnboardingError::TemplateNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Template not found")
        }
        Err(error @ OnboardingError::EmptyTemplateName)
        | Err(error @ OnboardingError::InvalidTriggerType) => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update template",
        ),
    }
}

async fn add_item_to_template(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_role_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: AddItemToChecklistTemplateRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let role_id = match parse_path_i64(&raw_role_id, "role_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_add_item_request(role_id, &req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    if let Err(response) = require_onboarding_manage_permission(&auth_user) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let item = match service
        .add_item_to_template(
            &auth_user,
            business_id,
            role_id,
            CreateTemplateItemParams {
                title: req.title,
                description: req.description.unwrap_or_default(),
                assignee_role: req.assignee_role.unwrap_or_default(),
                due_offset_days: req.due_offset_days.unwrap_or(0),
                requires_attachment: req.requires_attachment.unwrap_or(false),
            },
        )
        .await
    {
        Ok(item) => item,
        Err(OnboardingError::ChecklistAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(OnboardingError::TemplateNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Template not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to add item to template",
            )
        }
    };
    let response = AddItemToChecklistTemplateResponse {
        item: Some(Box::new(checklist_item_payload(item))),
    };
    json_response(StatusCode::OK, &go_add_item_response(&response))
}

async fn list_employee_checklists(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let limit = match parse_optional_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_optional_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_employee_checklists_query(employee_id);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let _ = ListEmployeeChecklistsRequest::default();
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let employee_id_value = employee_id.unwrap_or(0);
    if employee_id_value == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    let mut effective_limit = limit.unwrap_or(0);
    if effective_limit <= 0 {
        effective_limit = 20;
    }
    if effective_limit > 100 {
        effective_limit = 100;
    }
    let mut effective_offset = offset.unwrap_or(0);
    if effective_offset < 0 {
        effective_offset = 0;
    }
    let (checklists, total) = match service
        .list_employee_checklists(
            business_id,
            employee_id_value,
            ListEmployeeChecklistsParams {
                limit: effective_limit,
                offset: effective_offset,
            },
        )
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list checklists",
            )
        }
    };
    let response = ListEmployeeChecklistsResponse {
        checklists: checklists
            .into_iter()
            .map(employee_checklist_payload)
            .collect(),
        total,
        limit: effective_limit,
        offset: effective_offset,
    };
    json_response(
        StatusCode::OK,
        &go_list_employee_checklists_response(&response),
    )
}

async fn get_employee_checklist(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_employee_id): Path<String>,
) -> Response {
    let employee_id = match parse_path_i64(&raw_employee_id, "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if employee_id <= 0 {
        return validation_error_response(vec!["employee_id must be greater than 0".to_string()]);
    }
    let _ = GetEmployeeChecklistRequest { employee_id };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .get_latest_employee_checklist(business_id, employee_id)
        .await
    {
        Ok(checklist) => {
            let response = GetEmployeeChecklistResponse {
                checklist: Some(Box::new(employee_checklist_payload(checklist))),
            };
            json_response(
                StatusCode::OK,
                &go_get_employee_checklist_response(&response),
            )
        }
        Err(OnboardingError::ChecklistNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Checklist not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get checklist")
        }
    }
}

async fn trigger_checklist(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: TriggerChecklistRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_trigger_checklist_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let employee_id = req.employee_id;
    let template_id = req.template_id.unwrap_or(0);
    let trigger_date_raw = req.trigger_date.clone();
    if employee_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if template_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "template_id is required");
    }
    if trigger_date_raw.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "trigger_date is required");
    }
    let trigger_date = match NaiveDate::parse_from_str(&trigger_date_raw, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "trigger_date must be in YYYY-MM-DD format",
            )
        }
    };

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_onboarding_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .trigger_checklist(
            &auth_user,
            business_id,
            employee_id,
            template_id,
            trigger_date,
        )
        .await
    {
        Ok(checklist) => {
            let response = TriggerChecklistResponse {
                checklist: Some(Box::new(employee_checklist_payload(checklist))),
            };
            json_response(StatusCode::OK, &go_trigger_checklist_response(&response))
        }
        Err(OnboardingError::TemplateNotFound) | Err(OnboardingError::EmployeeNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Template or employee not found")
        }
        Err(OnboardingError::ChecklistAccessDenied) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to trigger checklist",
        ),
    }
}

async fn complete_checklist_item(
    State(_service): State<Arc<OnboardingService>>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let _req: CompleteChecklistItemRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    onekit_error_response(StatusCode::BAD_REQUEST, "checklist item id is required")
}

#[derive(Serialize)]
struct JsonLegacyGetEmployeeChecklistResponse {
    checklist: JsonEmployeeChecklist,
}

#[derive(Serialize)]
struct JsonLegacyCompleteChecklistItemResponse {
    success: bool,
}

fn legacy_invalid_request() -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request")
}

fn decode_legacy_attachment_value(
    value: Option<&serde_json::Value>,
) -> Result<Option<String>, Response> {
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) => Ok(Some(text.clone())),
        _ => Err(legacy_invalid_request()),
    }
}

fn parse_legacy_complete_attachment(bytes: &[u8]) -> Result<Option<String>, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let Some(start) = trimmed else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_slice(&bytes[start..]).map_err(|_| legacy_invalid_request())?;
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::Object(map) => {
            let snake = decode_legacy_attachment_value(map.get("attachment_url"))?;
            let camel = decode_legacy_attachment_value(map.get("attachmentUrl"))?;
            if let (Some(snake), Some(camel)) = (&snake, &camel) {
                if snake != camel {
                    return Err(legacy_invalid_request());
                }
            }
            Ok(snake.or(camel))
        }
        _ => Err(legacy_invalid_request()),
    }
}

async fn get_employee_checklist_legacy(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match first_query_value(raw_query.as_deref(), "employee_id") {
        None => 0_i64,
        Some(value) => match value.parse::<i64>() {
            Ok(parsed) => parsed,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!(
                        "invalid query parameter \"employee_id\": strconv.ParseInt: parsing \"{value}\": invalid syntax"
                    ),
                )
            }
        },
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let checklist_id = match raw_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid checklist id"),
    };
    if employee_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    match service
        .get_employee_checklist(business_id, employee_id, checklist_id)
        .await
    {
        Ok(checklist) => {
            let payload = JsonLegacyGetEmployeeChecklistResponse {
                checklist: JsonEmployeeChecklist::from(&employee_checklist_payload(checklist)),
            };
            json_response(StatusCode::OK, &payload)
        }
        Err(OnboardingError::ChecklistNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Checklist not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get checklist")
        }
    }
}

async fn complete_checklist_item_legacy(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let attachment_url = match parse_legacy_complete_attachment(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(url) = &attachment_url {
        if let Err(error) = validate_attachment_url(url) {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string());
        }
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_onboarding_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let item_id = match raw_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid item id"),
    };
    match service
        .complete_checklist_item(
            &auth_user,
            business_id,
            item_id,
            auth_user.user_id,
            attachment_url.as_deref(),
        )
        .await
    {
        Ok(()) => {
            let payload = JsonLegacyCompleteChecklistItemResponse { success: true };
            json_response(StatusCode::OK, &payload)
        }
        Err(OnboardingError::ChecklistItemNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Checklist item not found")
        }
        Err(OnboardingError::ChecklistAlreadyCompleted) => {
            onekit_error_response(StatusCode::CONFLICT, "Checklist item is already completed")
        }
        Err(OnboardingError::ChecklistAccessDenied) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error @ OnboardingError::InvalidAttachmentURL) => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete checklist item",
        ),
    }
}
