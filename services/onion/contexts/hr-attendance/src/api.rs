use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use chrono::NaiveDate;
use onion_hr_core::domain::CoreError;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::attendance::v1::types::{
    AttendanceClockInRequest, AttendanceClockInResponse, AttendanceClockOutRequest,
    AttendanceClockOutResponse, AttendanceRecordPayload, ListAttendanceResponse,
};

use crate::application::AttendanceService;
use crate::domain::{
    is_valid_clock_in_method, AttendanceError, AttendanceRecord, CLOCK_IN_METHOD_PIN,
    CLOCK_IN_METHOD_QR,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const MINIMUM_ATTENDANCE_DATE: &str = "1000-01-01";
const MAXIMUM_ATTENDANCE_DATE: &str = "9999-12-31";

pub fn router(service: Arc<AttendanceService>) -> Router {
    Router::new()
        .route("/hr/attendance", get(get_attendance_legacy))
        .route("/hr/attendance/v1/attendance", get(list_attendance))
        .route(
            "/hr/attendance/v1/attendance/clock-in",
            post(attendance_clock_in),
        )
        .route(
            "/hr/attendance/v1/attendance/clock-out",
            post(attendance_clock_out),
        )
        .route("/hr/employees/me/pin", put(set_clock_in_pin))
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

async fn read_body_bytes(request: Request, legacy: bool) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            if legacy {
                onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
            } else {
                onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
            }
        })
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

fn decode_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
    legacy: bool,
) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes).map_err(|_| {
        if legacy {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request")
        } else {
            onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
        }
    })
}

fn unix_time_or_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn attendance_payload(record: &AttendanceRecord) -> AttendanceRecordPayload {
    let closed = record.clock_out_at.is_some();
    AttendanceRecordPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        location_id: record.location_id,
        date: record.date.clone(),
        clock_in_at: unix_time_or_zero(record.clock_in_at),
        clock_out_at: record.clock_out_at.map(|time| time.and_utc().timestamp()),
        duration_minutes: if closed {
            Some(record.duration_minutes)
        } else {
            None
        },
        clock_in_method: record.clock_in_method.clone(),
        clock_in_lat: if record.clock_in_lat != 0.0 {
            Some(record.clock_in_lat)
        } else {
            None
        },
        clock_in_lng: if record.clock_in_lng != 0.0 {
            Some(record.clock_in_lng)
        } else {
            None
        },
        is_late: record.is_late,
        late_minutes: record.late_minutes,
        status: record.status.clone(),
        created_at: unix_time_or_zero(record.created_at),
        updated_at: unix_time_or_zero(record.updated_at),
    }
}

async fn resolve_identity(
    service: &AttendanceService,
    auth_user: &AuthUser,
) -> Result<(i64, i64), Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    let business_id = service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())?;
    let Some(core) = service.core() else {
        return Err(permission_denied());
    };
    match core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(employee_id) if employee_id > 0 => Ok((business_id, employee_id)),
        Ok(_) | Err(CoreError::EmployeeNotFound) => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "No employee record is linked to this account",
        )),
        Err(_) => Err(onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to resolve employee profile",
        )),
    }
}

fn parse_legacy_query_i64(raw_query: Option<&str>, key: &str) -> Result<i64, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) => value.parse::<i64>().map_err(|error| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &legacy_query_error(key, &value, &error),
            )
        }),
    }
}

fn parse_legacy_query_i32(raw_query: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|error| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &legacy_query_error(key, &value, &error),
            )
        }),
    }
}

fn legacy_query_error(key: &str, value: &str, error: &impl std::fmt::Display) -> String {
    let text = error.to_string();
    let reason = if text.contains("too large")
        || text.contains("too small")
        || text.contains("out of range")
    {
        "value out of range".to_string()
    } else {
        "invalid syntax".to_string()
    };
    format!("invalid query parameter \"{key}\": strconv.ParseInt: parsing \"{value}\": {reason}")
}

fn parse_query_optional_i32(
    raw_query: Option<&str>,
    key: &str,
    kind_message: &str,
) -> Result<i32, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) if value.is_empty() => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|_| {
            onekit_error_response(StatusCode::BAD_REQUEST, &format!("{key} {kind_message}"))
        }),
    }
}

fn normalize_pagination(limit: i32, offset: i32) -> Result<(i32, i32), Response> {
    if limit < 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "limit must be non-negative",
        ));
    }
    if limit > 100 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "limit must be at most 100",
        ));
    }
    if offset < 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "offset must be non-negative",
        ));
    }
    Ok((if limit == 0 { 50 } else { limit }, offset))
}

fn parse_attendance_date(raw: &str, field: &str) -> Result<NaiveDate, Response> {
    if raw.len() != 10 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("{field} must use YYYY-MM-DD"),
        ));
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("{field} must use YYYY-MM-DD"),
        )
    })
}

fn normalize_date_range(
    date_from: &str,
    date_to: &str,
    date_from_field: &str,
    date_to_field: &str,
) -> Result<(NaiveDate, NaiveDate), Response> {
    let from_text = if date_from.is_empty() {
        MINIMUM_ATTENDANCE_DATE
    } else {
        date_from
    };
    let to_text = if date_to.is_empty() {
        MAXIMUM_ATTENDANCE_DATE
    } else {
        date_to
    };
    let from = parse_attendance_date(from_text, date_from_field)?;
    let to = parse_attendance_date(to_text, date_to_field)?;
    if from > to {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "date_from must not be after date_to",
        ));
    }
    Ok((from, to))
}

#[derive(Serialize)]
struct LegacyAttendanceListResponse {
    records: Vec<AttendanceRecordPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

pub(super) async fn get_attendance_legacy(
    State(service): State<Arc<AttendanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let owner_id = match parse_legacy_query_i64(raw_query.as_deref(), "owner_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match parse_legacy_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let date_from = first_query_value(raw_query.as_deref(), "date_from").unwrap_or_default();
    let date_to = first_query_value(raw_query.as_deref(), "date_to").unwrap_or_default();
    let limit = match parse_legacy_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_legacy_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    if !auth_user.has_app_access(APP_HR) {
        return permission_denied();
    }
    let (business_id, resolved_employee_id) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if (owner_id != 0 && owner_id != business_id)
        || (employee_id != 0 && employee_id != resolved_employee_id)
    {
        return permission_denied();
    }
    let (from, to) = match normalize_date_range(&date_from, &date_to, "date_from", "date_to") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let (limit, offset) = match normalize_pagination(limit, offset) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let (records, total) = match service
        .get_my_attendance(
            business_id,
            resolved_employee_id,
            crate::domain::ListAttendanceParams {
                employee_id: resolved_employee_id,
                date_from: from,
                date_to: to,
                limit,
                offset,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Failed to get attendance for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get attendance",
            );
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyAttendanceListResponse {
            records: records.iter().map(attendance_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

pub(super) async fn list_attendance(
    State(service): State<Arc<AttendanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_optional_i32(raw_query.as_deref(), "limit", "must be an integer")
    {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset =
        match parse_query_optional_i32(raw_query.as_deref(), "offset", "must be an integer") {
            Ok(value) => value,
            Err(response) => return response,
        };
    let (limit, offset) = match normalize_pagination(limit, offset) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(value) = first_query_value(raw_query.as_deref(), "employee_id") {
        if value.parse::<i64>().is_err() {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid query parameter employee_id: must be an integer",
            );
        }
    }
    let date = first_query_value(raw_query.as_deref(), "date");
    let (business_id, employee_id) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let date_ref = date.as_deref().unwrap_or("");
    let (from, to) = match normalize_date_range(date_ref, date_ref, "date_from", "date_to") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let (records, total) = match service
        .get_my_attendance(
            business_id,
            employee_id,
            crate::domain::ListAttendanceParams {
                employee_id,
                date_from: from,
                date_to: to,
                limit,
                offset,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => {
            eprintln!("Failed to get attendance for business {business_id}: {error:?}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get attendance",
            );
        }
    };
    json_response(
        StatusCode::OK,
        &ListAttendanceResponse {
            records: records.iter().map(attendance_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

pub(super) async fn attendance_clock_in(
    State(service): State<Arc<AttendanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: AttendanceClockInRequest = match decode_body(&bytes, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.method.is_empty() {
        violations.push("method is required".to_string());
    }
    if let Some(location_id) = req.location_id {
        if location_id < 0 {
            violations.push("location_id must be greater than or equal to 0".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let (business_id, employee_id) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = req.location_id.unwrap_or(0);
    if !is_valid_clock_in_method(&req.method) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "invalid clock_in_method");
    }
    if req.method == CLOCK_IN_METHOD_QR {
        let token = req.qr_token.unwrap_or_default();
        if token.is_empty() {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "qr_token is required for QR clock-in",
            );
        }
        if service
            .validate_qr_token(business_id, location_id, &token)
            .is_err()
        {
            return onekit_error_response(StatusCode::UNAUTHORIZED, "Invalid or expired QR token");
        }
    }
    if req.method == CLOCK_IN_METHOD_PIN {
        let pin = req.pin.unwrap_or_default();
        if pin.is_empty() {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "pin is required for PIN clock-in",
            );
        }
        if service.is_pin_locked(business_id, employee_id) {
            return onekit_error_response(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many failed PIN attempts; try again later",
            );
        }
        match service.validate_pin(business_id, employee_id, &pin).await {
            Ok(()) => {}
            Err(AttendanceError::PinNotSet) => {
                return onekit_error_response(
                    StatusCode::PRECONDITION_FAILED,
                    "Employee has not set a clock-in PIN",
                )
            }
            Err(AttendanceError::InvalidPin) => {
                return onekit_error_response(StatusCode::UNAUTHORIZED, "Invalid PIN")
            }
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to validate PIN",
                )
            }
        }
    }
    let record = AttendanceRecord {
        employee_id,
        location_id,
        clock_in_method: req.method,
        clock_in_lat: req.lat.unwrap_or(0.0),
        clock_in_lng: req.lng.unwrap_or(0.0),
        ..Default::default()
    };
    match service.clock_in(business_id, record).await {
        Ok(created) => json_response(
            StatusCode::OK,
            &AttendanceClockInResponse {
                record: Some(Box::new(attendance_payload(&created))),
            },
        ),
        Err(AttendanceError::AlreadyClockedIn) => {
            onekit_error_response(StatusCode::CONFLICT, "Already clocked in")
        }
        Err(AttendanceError::InvalidClockInMethod) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid clock-in method")
        }
        Err(AttendanceError::ClockInMethodDisabled) => {
            onekit_error_response(StatusCode::FORBIDDEN, "This clock-in method is not enabled")
        }
        Err(AttendanceError::GeofenceViolation) => onekit_error_response(
            StatusCode::FORBIDDEN,
            "Location is outside the allowed geofence",
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to clock in"),
    }
}

pub(super) async fn attendance_clock_out(
    State(service): State<Arc<AttendanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: AttendanceClockOutRequest = match decode_body(&bytes, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.attendance_record_id {
        None => violations.push("attendance_record_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("attendance_record_id must be greater than 0".to_string())
        }
        _ => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let (business_id, employee_id) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if employee_id <= 0 {
        return permission_denied();
    }
    match service.clock_out(business_id, employee_id).await {
        Ok(updated) => json_response(
            StatusCode::OK,
            &AttendanceClockOutResponse {
                record: Some(Box::new(attendance_payload(&updated))),
            },
        ),
        Err(AttendanceError::NotClockedIn) => {
            onekit_error_response(StatusCode::CONFLICT, "Not currently clocked in")
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to clock out"),
    }
}

#[derive(Debug, Default, Deserialize)]
struct LegacySetPinRequest {
    #[serde(default)]
    pin: String,
}

#[derive(Serialize)]
struct LegacySetPinResponse {
    success: bool,
}

pub(super) async fn set_clock_in_pin(
    State(service): State<Arc<AttendanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, true).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacySetPinRequest = match decode_body(&bytes, true) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.pin.len() < 4 || req.pin.len() > 6 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "pin must be 4-6 digits");
    }
    if !req.pin.bytes().all(|byte| byte.is_ascii_digit()) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "pin must contain only digits");
    }
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let Some(core) = service.core() else {
        return permission_denied();
    };
    let employee_id = match core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return permission_denied(),
    };
    match service
        .set_clock_in_pin(business_id, employee_id, &req.pin)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &LegacySetPinResponse { success: true }),
        Err(AttendanceError::AttendanceNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Employee not found")
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to set PIN"),
    }
}

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod session_tests;
