use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i64,
    validation_error_response,
};
use voxie_contracts::contracts::hr::equipment::v1::types::{
    ApproveEquipmentBody, ApproveEquipmentResponse, AssetPayload, CreateEquipmentRequestRequest,
    CreateEquipmentRequestResponse, EquipmentRequestPayload, ListAssetsResponse,
    ListEquipmentRequestsResponse,
};

use crate::application::EquipmentService;
use crate::domain::{
    is_valid_asset_condition, parse_date_strict, AssetRecord, CreateEquipmentRequestParams,
    EquipmentError, EquipmentRequestRecord, ListAssetsParams,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<EquipmentService>) -> Router {
    Router::new()
        .route("/hr/equipment/v1/assets", get(list_assets))
        .route(
            "/hr/equipment/v1/requests",
            get(list_equipment_requests).post(create_equipment_request),
        )
        .route(
            "/hr/equipment/v1/requests/{equipment_request_id}/approve",
            axum::routing::patch(approve_equipment_request),
        )
        .with_state(service)
}

fn unix_or_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn equipment_request_payload(record: EquipmentRequestRecord) -> EquipmentRequestPayload {
    EquipmentRequestPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        equipment_type: record.item_name,
        description: record.reason,
        urgency: String::new(),
        needed_by_date: if record.needed_by_date.is_empty() {
            None
        } else {
            Some(record.needed_by_date)
        },
        status: record.status,
        current_approval_level: record.current_approval_level,
        approved_by: if record.approved_by == 0 {
            None
        } else {
            Some(record.approved_by)
        },
        delivered_at: None,
        created_at: unix_or_zero(record.created_at),
        updated_at: unix_or_zero(record.updated_at),
    }
}

fn asset_payload(asset: AssetRecord) -> AssetPayload {
    let condition = if asset.condition.is_empty() {
        "good".to_string()
    } else {
        asset.condition
    };
    AssetPayload {
        id: asset.id,
        owner_id: asset.owner_id,
        employee_id: asset.assigned_to,
        name: asset.name,
        serial_number: if asset.serial_number.is_empty() {
            None
        } else {
            Some(asset.serial_number)
        },
        assigned_date: String::new(),
        returned_date: None,
        condition,
        created_at: unix_or_zero(asset.created_at),
        updated_at: unix_or_zero(asset.updated_at),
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
    serde_json::from_slice::<Option<T>>(bytes)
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

fn require_authenticated(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

async fn resolve_business(
    service: &EquipmentService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_assets(
    State(service): State<Arc<EquipmentService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let condition = first_query_value(raw_query.as_deref(), "condition").unwrap_or_default();

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let condition = condition.trim().to_string();
    if !condition.is_empty() && !is_valid_asset_condition(&condition) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "condition must be one of new, good, fair, damaged",
        );
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let params = ListAssetsParams {
        location_id: None,
        status: None,
        condition: if condition.is_empty() {
            None
        } else {
            Some(condition)
        },
        assigned_to: employee_id.filter(|value| *value != 0),
        limit: 20,
        offset: 0,
    };
    let (assets, total) = match service.list_assets(business_id, params).await {
        Ok(result) => result,
        Err(EquipmentError::InvalidAssetCondition) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "condition must be one of new, good, fair, damaged",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list assets",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListAssetsResponse {
            assets: assets.into_iter().map(asset_payload).collect(),
            total,
            limit: 20,
            offset: 0,
        },
    )
}

async fn list_equipment_requests(
    State(service): State<Arc<EquipmentService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status").unwrap_or_default();

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (requests, total) = match service
        .list_equipment_requests(
            business_id,
            crate::domain::ListEquipmentRequestsParams {
                employee_id: employee_id.unwrap_or(0),
                status,
                limit: 50,
                offset: 0,
            },
        )
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list equipment requests",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListEquipmentRequestsResponse {
            requests: requests
                .into_iter()
                .map(equipment_request_payload)
                .collect(),
            total,
            limit: 50,
            offset: 0,
        },
    )
}

async fn create_equipment_request(
    State(service): State<Arc<EquipmentService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateEquipmentRequestRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };

    let mut violations = Vec::new();
    match req.employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.equipment_type.is_empty() {
        violations.push("equipment_type is required".to_string());
    }
    if req.description.is_empty() {
        violations.push("description is required".to_string());
    }
    if req.urgency.is_empty() {
        violations.push("urgency is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let employee_id = req.employee_id.unwrap_or(0);
    if employee_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    let item_name = req.equipment_type.trim().to_string();
    if item_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "item_name is required");
    }
    let mut needed_by_date = req.needed_by_date.unwrap_or_default().trim().to_string();
    if !needed_by_date.is_empty() {
        let parsed = match parse_date_strict(&needed_by_date) {
            Some(parsed) => parsed,
            None => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "needed_by_date must be in YYYY-MM-DD format",
                )
            }
        };
        needed_by_date = parsed.format("%Y-%m-%d").to_string();
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_equipment_request(
            &auth_user,
            business_id,
            CreateEquipmentRequestParams {
                employee_id,
                item_name,
                quantity: 1,
                reason: req.description,
                needed_by_date,
            },
        )
        .await
    {
        Ok(created) => created,
        Err(EquipmentError::EmployeeNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Employee not found in this business",
            )
        }
        Err(EquipmentError::AccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(EquipmentError::InvalidNeededByDate) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "needed_by_date must be in YYYY-MM-DD format",
            )
        }
        Err(EquipmentError::EmptyItemName) | Err(EquipmentError::NonPositiveQuantity) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "invalid equipment request")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create equipment request",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateEquipmentRequestResponse {
            request: Some(Box::new(equipment_request_payload(created))),
        },
    )
}

async fn approve_equipment_request(
    State(service): State<Arc<EquipmentService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<ApproveEquipmentBody>> = match decode_optional_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let request_id = match parse_path_i64(&raw_id, "equipment_request_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if request_id <= 0 {
        return validation_error_response(vec![
            "equipment_request_id must be greater than 0".to_string()
        ]);
    }

    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let Some(body) = body else {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "request body with the approval decision is required",
        );
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .approve_equipment_request(
            &auth_user,
            business_id,
            request_id,
            body.approved,
            String::new(),
        )
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to process equipment request",
        );
    }
    json_response(StatusCode::OK, &ApproveEquipmentResponse { success: true })
}
