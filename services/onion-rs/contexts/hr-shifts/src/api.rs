use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::{Deserialize, Deserializer, Serialize};
use voxie_contracts::contracts::hr::shift::v1::types::{
    AvailabilityPayload, CreateShiftAssignmentResponse, CreateShiftRequest, CreateShiftResponse,
    DeleteAvailabilityResponse, DeleteShiftResponse, GetRosterResponse, ListAvailabilityResponse,
    ListShiftsResponse, PublishRosterResponse, SetAvailabilityResponse, ShiftAssignmentPayload,
    ShiftPayload, UpdateShiftRequest, UpdateShiftResponse,
};

use crate::application::ShiftService;
use crate::domain::{
    is_valid_shift_status, is_valid_shift_time, parse_date_strict, AvailabilityRecord, BreakRecord,
    ConflictInfo, ListAvailabilityParams, ListShiftsParams, RosterParams, ShiftError, ShiftRecord,
    StartBreakInput, NO_DAY_OF_WEEK,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const DEFAULT_LIST_LIMIT: i32 = 50;
const MAX_LIST_LIMIT: i32 = 100;

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn de_opt_i64_flexible<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_i64()
            .map(Some)
            .ok_or_else(|| serde::de::Error::custom("invalid integer")),
        Some(serde_json::Value::String(text)) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                Ok(Some(0))
            } else {
                trimmed
                    .parse::<i64>()
                    .map(Some)
                    .map_err(serde::de::Error::custom)
            }
        }
        _ => Err(serde::de::Error::custom("invalid integer")),
    }
}

fn de_opt_i32_flexible<'de, D>(deserializer: D) -> Result<Option<i32>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(de_opt_i64_flexible(deserializer)?.map(|value| value as i32))
}

#[derive(Default, Deserialize)]
struct LegacyCreateShiftBody {
    #[serde(
        default,
        alias = "locationId",
        deserialize_with = "de_opt_i64_flexible"
    )]
    location_id: Option<i64>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "startTime")]
    start_time: Option<String>,
    #[serde(default, alias = "endTime")]
    end_time: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default, alias = "staffId", deserialize_with = "de_opt_i64_flexible")]
    staff_id: Option<i64>,
    #[serde(
        default,
        alias = "departmentId",
        deserialize_with = "de_opt_i64_flexible"
    )]
    department_id: Option<i64>,
    #[serde(default)]
    date: Option<String>,
    #[serde(
        default,
        alias = "breakDurationMinutes",
        deserialize_with = "de_opt_i32_flexible"
    )]
    break_duration_minutes: Option<i32>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

#[derive(Default, Deserialize)]
struct LegacyUpdateShiftBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
    #[serde(default, deserialize_with = "null_default")]
    location_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    name: String,
    #[serde(default, deserialize_with = "null_default")]
    start_time: String,
    #[serde(default, deserialize_with = "null_default")]
    end_time: String,
    #[serde(default, deserialize_with = "null_default")]
    color: String,
    #[serde(default, deserialize_with = "null_default")]
    department_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    date: String,
    #[serde(default, deserialize_with = "null_default")]
    break_duration_minutes: i32,
    #[serde(default, deserialize_with = "null_default")]
    status: String,
    #[serde(default, deserialize_with = "null_default")]
    notes: String,
}

#[derive(Default, Deserialize)]
struct LegacyIdBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
}

#[derive(Default, Deserialize)]
struct LegacyAssignmentBody {
    #[serde(default, deserialize_with = "null_default")]
    employee_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    shift_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    date: String,
}

#[derive(Default, Deserialize)]
struct LegacyPublishBody {
    #[serde(default, deserialize_with = "null_default")]
    location_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    week_start: String,
}

#[derive(Default, Deserialize)]
struct FlexibleSetAvailabilityBody {
    #[serde(default, deserialize_with = "de_opt_i64_flexible")]
    id: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64_flexible")]
    staff_id: Option<i64>,
    #[serde(default)]
    day_of_week: Option<i32>,
    #[serde(default)]
    specific_date: Option<String>,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default)]
    is_available: Option<bool>,
}

#[derive(Default, Deserialize)]
struct BreakStartBody {
    #[serde(default, deserialize_with = "null_default")]
    employee_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    staff_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    staff_name: String,
    #[serde(default, deserialize_with = "null_default", rename = "type")]
    break_type: String,
}

#[derive(Default, Deserialize)]
struct BreakEndBody {
    #[serde(default, deserialize_with = "null_default", rename = "id")]
    _id: i64,
}

#[derive(Serialize)]
struct ShiftEnvelope {
    shift: Option<Box<ShiftPayload>>,
}

#[derive(Serialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(Serialize)]
struct LegacyListShiftsResponse {
    shifts: Vec<ShiftPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct LegacyAssignmentEnvelope {
    assignment: Option<Box<ShiftAssignmentPayload>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<String>,
}

#[derive(Serialize)]
struct ConflictPayload {
    employee_id: i64,
    date: String,
    conflict_type: String,
    description: String,
}

#[derive(Serialize)]
struct LegacyRosterResponse {
    assignments: Vec<ShiftAssignmentPayload>,
    conflicts: Option<Vec<ConflictPayload>>,
}

#[derive(Serialize)]
struct LegacyListAvailabilityResponse {
    entries: Vec<AvailabilityPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct LegacySetAvailabilityResponse {
    entry: Option<Box<AvailabilityPayload>>,
}

#[derive(Serialize)]
struct BreakPayload {
    id: i64,
    employee_id: i64,
    staff_id: i64,
    staff_name: String,
    #[serde(rename = "type")]
    break_type: String,
    start: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_min: Option<i32>,
}

#[derive(Serialize)]
struct LegacyListBreaksResponse {
    breaks: Vec<BreakPayload>,
}

#[derive(Serialize)]
struct BreakEnvelope {
    #[serde(rename = "break")]
    break_record: BreakPayload,
}

#[derive(Serialize)]
struct EndBreakResponse {
    #[serde(rename = "break")]
    break_record: BreakPayload,
    success: bool,
}

#[derive(Serialize)]
struct MyScheduleShiftPayload {
    id: i64,
    source: String,
    date: String,
    start_time: String,
    end_time: String,
    status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    color: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    notes: String,
    published: bool,
}

#[derive(Serialize)]
struct MyScheduleResponse {
    week_start: String,
    shifts: Vec<MyScheduleShiftPayload>,
}

pub fn router(service: Arc<ShiftService>) -> Router {
    Router::new()
        .route(
            "/hr/shifts",
            get(list_shifts_legacy)
                .post(create_shift_legacy)
                .put(update_shift_legacy)
                .delete(delete_shift_legacy),
        )
        .route(
            "/hr/shifts/availability",
            get(list_availability_legacy)
                .post(set_availability_legacy)
                .delete(delete_availability_legacy),
        )
        .route(
            "/hr/shift/v1/availability",
            get(list_availability_v1).post(set_availability_v1),
        )
        .route(
            "/hr/shift/v1/availability/{id}",
            delete(delete_availability_v1),
        )
        .route("/hr/shifts/breaks", get(list_breaks).post(start_break))
        .route("/hr/shifts/breaks/{id}/end", post(end_break))
        .route("/hr/shifts/roster", get(get_roster_legacy))
        .route(
            "/hr/shifts/roster/assignments",
            post(create_assignment_legacy),
        )
        .route("/hr/shifts/roster/publish", post(publish_roster_legacy))
        .route("/hr/shifts/my-schedule", get(get_my_schedule))
        .route(
            "/hr/shift/v1/shifts",
            get(list_shifts_v1)
                .post(create_shift_v1)
                .put(update_shift_v1)
                .delete(delete_shift_v1),
        )
        .route("/hr/shift/v1/assignments", post(create_assignment_v1))
        .route("/hr/shift/v1/roster/{location_id}", get(get_roster_v1))
        .route("/hr/shift/v1/roster/publish", post(publish_roster_v1))
        .with_state(service)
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

fn is_null(bytes: &[u8]) -> bool {
    let start = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    matches!(start, Some(index) if &bytes[index..] == b"null")
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) || is_null(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn decode_query_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    if is_blank(bytes) || is_null(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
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

fn require_shift_permission(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || !auth_user.has_app_permission(APP_HR, "hr:schedules:manage")
        || !auth_user.has_any_app_scope(APP_HR)
    {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

async fn resolve_business(service: &ShiftService, auth_user: &AuthUser) -> Result<i64, Response> {
    require_authenticated(auth_user)?;
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn shift_business(service: &ShiftService, auth_user: &AuthUser) -> Result<i64, Response> {
    require_shift_permission(auth_user)?;
    resolve_business(service, auth_user).await
}

fn zero_unix() -> i64 {
    -62_135_596_800
}

fn unix_opt(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or_else(zero_unix)
}

fn format_rfc3339(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn shift_payload(record: ShiftRecord) -> ShiftPayload {
    ShiftPayload {
        id: record.id,
        owner_id: record.owner_id,
        location_id: record.location_id,
        name: record.name,
        start_time: record.start_time,
        end_time: record.end_time,
        color: record.color,
        staff_id: if record.staff_id == 0 {
            None
        } else {
            Some(record.staff_id)
        },
        department_id: if record.department_id == 0 {
            None
        } else {
            Some(record.department_id)
        },
        date: if record.date.is_empty() {
            None
        } else {
            Some(record.date)
        },
        break_duration_minutes: if record.break_duration_minutes == 0 {
            None
        } else {
            Some(record.break_duration_minutes)
        },
        status: if record.status.is_empty() {
            None
        } else {
            Some(record.status)
        },
        clock_in_at: record.clock_in_at.map(|time| time.and_utc().timestamp()),
        clock_out_at: record.clock_out_at.map(|time| time.and_utc().timestamp()),
        hours_worked: if record.hours_worked == 0.0 {
            None
        } else {
            Some(record.hours_worked)
        },
        overtime_hours: if record.overtime_hours == 0.0 {
            None
        } else {
            Some(record.overtime_hours)
        },
        notes: if record.notes.is_empty() {
            None
        } else {
            Some(record.notes)
        },
        created_at: unix_opt(record.created_at),
        updated_at: unix_opt(record.updated_at),
    }
}

fn assignment_payload(record: crate::domain::ShiftAssignmentRecord) -> ShiftAssignmentPayload {
    ShiftAssignmentPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        shift_id: record.shift_id,
        date: record.date,
        status: record.status,
        created_at: unix_opt(record.created_at),
        updated_at: unix_opt(record.updated_at),
    }
}

fn availability_payload(record: AvailabilityRecord) -> AvailabilityPayload {
    AvailabilityPayload {
        id: record.id,
        staff_id: record.staff_id,
        owner_id: record.owner_id,
        day_of_week: if record.day_of_week == NO_DAY_OF_WEEK {
            None
        } else {
            Some(record.day_of_week)
        },
        specific_date: if record.specific_date.is_empty() {
            None
        } else {
            Some(record.specific_date)
        },
        start_time: record.start_time,
        end_time: record.end_time,
        is_available: record.is_available,
        created_at: unix_opt(record.created_at),
        updated_at: unix_opt(record.updated_at),
    }
}

fn break_payload(record: BreakRecord) -> BreakPayload {
    BreakPayload {
        id: record.id,
        employee_id: record.employee_id,
        staff_id: record.staff_id,
        staff_name: record.staff_name,
        break_type: record.break_type,
        start: format_rfc3339(record.started_at),
        end: record
            .ended_at
            .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string()),
        duration_min: record.duration_minutes,
    }
}

fn conflict_payload(conflict: ConflictInfo) -> ConflictPayload {
    ConflictPayload {
        employee_id: conflict.employee_id,
        date: conflict.date,
        conflict_type: conflict.conflict_type,
        description: conflict.description,
    }
}

fn validate_create_shift(
    location_id: i64,
    name: &str,
    start_time: &str,
    end_time: &str,
    color: &str,
    staff_id: i64,
    date: &str,
    status: &str,
) -> Result<(String, String, String, String), Response> {
    let start_time = start_time.trim().to_string();
    let end_time = end_time.trim().to_string();
    let date = date.trim().to_string();
    let status = status.trim().to_string();
    let color = color.trim().to_string();
    if start_time.is_empty() || end_time.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "start_time and end_time are required",
        ));
    }
    if !is_valid_shift_time(&start_time) || !is_valid_shift_time(&end_time) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "start_time and end_time must use HH:MM or HH:MM:SS",
        ));
    }
    if !is_valid_shift_status(&status) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid shift status",
        ));
    }
    if color.len() > 10 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "color must be at most 10 characters",
        ));
    }
    if !date.is_empty() && parse_date_strict(&date).is_none() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "date must use YYYY-MM-DD",
        ));
    }
    if staff_id != 0 {
        if date.is_empty() {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "date is required when staff_id is set",
            ));
        }
        return Ok((start_time, end_time, date, status));
    }
    if location_id == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "location_id is required for a shift template",
        ));
    }
    if name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "name is required for a shift template",
        ));
    }
    Ok((start_time, end_time, date, status))
}

fn shift_create_error(error: ShiftError) -> Response {
    match error {
        ShiftError::EmptyShiftName | ShiftError::EmptyShiftDate | ShiftError::EmptyShiftTime => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message())
        }
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to create shift"),
    }
}

fn shift_update_error(error: ShiftError) -> Response {
    match error {
        ShiftError::ShiftNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Shift not found")
        }
        ShiftError::EmptyShiftName | ShiftError::EmptyShiftDate | ShiftError::EmptyShiftTime => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message())
        }
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update shift"),
    }
}

async fn list_shifts_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let staff_id = match parse_query_i64(raw_query.as_deref(), "staff_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = match parse_query_i64(raw_query.as_deref(), "location_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let date = first_query_value(raw_query.as_deref(), "date").unwrap_or_default();
    let kind = first_query_value(raw_query.as_deref(), "kind").unwrap_or_default();
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !matches!(kind.as_str(), "" | "template" | "attendance") {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "kind must be either template or attendance",
        );
    }
    let mut limit = limit;
    if limit <= 0 {
        limit = DEFAULT_LIST_LIMIT;
    }
    if limit > MAX_LIST_LIMIT {
        limit = MAX_LIST_LIMIT;
    }
    let (shifts, total) = match service
        .list_shifts(
            business_id,
            ListShiftsParams {
                limit,
                offset,
                staff_id,
                date,
                location_id,
                kind,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list shifts",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyListShiftsResponse {
            shifts: shifts.into_iter().map(shift_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

async fn create_shift_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyCreateShiftBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = req.location_id.unwrap_or(0);
    let staff_id = req.staff_id.unwrap_or(0);
    let name = req.name.unwrap_or_default();
    let date = req.date.unwrap_or_default();
    let status = req.status.unwrap_or_default();
    let color = req.color.unwrap_or_default();
    let (start_time, end_time, date, status) = match validate_create_shift(
        location_id,
        &name,
        &req.start_time.unwrap_or_default(),
        &req.end_time.unwrap_or_default(),
        &color,
        staff_id,
        &date,
        &status,
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_shift(
            business_id,
            ShiftRecord {
                location_id,
                name,
                start_time,
                end_time,
                color,
                staff_id,
                department_id: req.department_id.unwrap_or(0),
                date,
                break_duration_minutes: req.break_duration_minutes.unwrap_or(0),
                status,
                notes: req.notes.unwrap_or_default(),
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => return shift_create_error(error),
    };
    json_response(
        StatusCode::OK,
        &ShiftEnvelope {
            shift: Some(Box::new(shift_payload(created))),
        },
    )
}

async fn update_shift_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUpdateShiftBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let updated = match service
        .update_shift(
            business_id,
            ShiftRecord {
                id: req.id,
                location_id: req.location_id,
                name: req.name,
                start_time: req.start_time,
                end_time: req.end_time,
                color: req.color,
                department_id: req.department_id,
                date: req.date,
                break_duration_minutes: req.break_duration_minutes,
                status: req.status,
                notes: req.notes,
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => return shift_update_error(error),
    };
    json_response(
        StatusCode::OK,
        &ShiftEnvelope {
            shift: Some(Box::new(shift_payload(updated))),
        },
    )
}

async fn delete_shift_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let id = if is_blank(&bytes) {
        match parse_query_i64(raw_query.as_deref(), "id") {
            Ok(value) => value,
            Err(response) => return response,
        }
    } else {
        let body: LegacyIdBody = match decode_query_body(&bytes) {
            Ok(value) => value,
            Err(response) => return response,
        };
        body.id
    };
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete_shift(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(ShiftError::ShiftNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Shift not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete shift")
        }
    }
}

async fn create_assignment_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyAssignmentBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.employee_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if req.shift_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "shift_id is required");
    }
    if req.date.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date is required");
    }
    if parse_date_strict(&req.date).is_none() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    handle_create_assignment(
        &service,
        business_id,
        req.employee_id,
        req.shift_id,
        req.date,
        false,
    )
    .await
}

async fn handle_create_assignment(
    service: &ShiftService,
    business_id: i64,
    employee_id: i64,
    shift_id: i64,
    date: String,
    versioned: bool,
) -> Response {
    let (created, warnings) = match service
        .create_shift_assignment(
            business_id,
            crate::domain::ShiftAssignmentRecord {
                employee_id,
                shift_id,
                date,
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(ShiftError::ShiftNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Shift not found")
        }
        Err(ShiftError::RosterConflict) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "Shift assignment conflicts with approved leave or another shift",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create shift assignment",
            )
        }
    };
    if versioned {
        json_response(
            StatusCode::OK,
            &CreateShiftAssignmentResponse {
                assignment: Some(Box::new(assignment_payload(created))),
                warnings,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacyAssignmentEnvelope {
                assignment: Some(Box::new(assignment_payload(created))),
                warnings,
            },
        )
    }
}

async fn get_roster_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let location_id = match parse_query_i64(raw_query.as_deref(), "location_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let week_start = first_query_value(raw_query.as_deref(), "week_start").unwrap_or_default();
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (assignments, conflicts) = match service
        .get_roster(
            business_id,
            RosterParams {
                location_id,
                week_start,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get roster")
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyRosterResponse {
            assignments: assignments.into_iter().map(assignment_payload).collect(),
            conflicts: if conflicts.is_empty() {
                None
            } else {
                Some(conflicts.into_iter().map(conflict_payload).collect())
            },
        },
    )
}

async fn publish_roster_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyPublishBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.week_start.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "week_start is required");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .publish_roster(business_id, req.location_id, &req.week_start)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to publish roster",
        );
    }
    json_response(StatusCode::OK, &SuccessResponse { success: true })
}

async fn get_my_schedule(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let week_start = first_query_value(raw_query.as_deref(), "week_start").unwrap_or_default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (week_start, shifts) = match service
        .get_my_schedule(business_id, auth_user.user_id, &week_start)
        .await
    {
        Ok(value) => value,
        Err(ShiftError::InvalidScheduleDate) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "week_start must be a valid YYYY-MM-DD date",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get employee schedule",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &MyScheduleResponse {
            week_start,
            shifts: shifts
                .into_iter()
                .map(|shift| MyScheduleShiftPayload {
                    id: shift.id,
                    source: shift.source,
                    date: shift.date,
                    start_time: shift.start_time,
                    end_time: shift.end_time,
                    status: shift.status,
                    name: shift.name,
                    color: shift.color,
                    notes: shift.notes,
                    published: shift.published,
                })
                .collect(),
        },
    )
}

fn availability_error(error: ShiftError, op: &str) -> Response {
    match error {
        ShiftError::PermissionDenied => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        ShiftError::AvailabilityNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Availability entry not found")
        }
        ShiftError::StaffNotLinked => onekit_error_response(
            StatusCode::FORBIDDEN,
            "No staff record is linked to this account",
        ),
        ShiftError::AvailabilityKindAmbiguous
        | ShiftError::AvailabilityDayOutOfRange
        | ShiftError::AvailabilityDateInvalid
        | ShiftError::AvailabilityTimeInvalid => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message())
        }
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to {op}"),
        ),
    }
}

fn parse_availability_query(raw_query: Option<&str>) -> Result<ListAvailabilityParams, Response> {
    let staff_id = parse_query_i64(raw_query, "staff_id")?;
    let mut day_of_week = None;
    if first_query_value(raw_query, "day_of_week").is_some() {
        day_of_week = Some(parse_query_i32(raw_query, "day_of_week")?);
    }
    let date_from = first_query_value(raw_query, "date_from").unwrap_or_default();
    let date_to = first_query_value(raw_query, "date_to").unwrap_or_default();
    let limit = parse_query_i32(raw_query, "limit")?;
    let offset = parse_query_i32(raw_query, "offset")?;
    Ok(ListAvailabilityParams {
        limit,
        offset,
        staff_id,
        day_of_week,
        date_from,
        date_to,
    })
}

async fn handle_list_availability(
    service: Arc<ShiftService>,
    auth_user: AuthUser,
    raw_query: Option<String>,
    versioned: bool,
) -> Response {
    let params = match parse_availability_query(raw_query.as_deref()) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let response_offset = params.offset;
    let requested_limit = params.limit;
    let (entries, total) = match service
        .list_availability(&auth_user, business_id, auth_user.user_id, params)
        .await
    {
        Ok(value) => value,
        Err(error) => return availability_error(error, "list availability"),
    };
    let payloads: Vec<AvailabilityPayload> =
        entries.into_iter().map(availability_payload).collect();
    let mut response_limit = requested_limit;
    if response_limit <= 0 {
        response_limit = 20;
    }
    if response_limit > 100 {
        response_limit = 100;
    }
    if versioned {
        json_response(
            StatusCode::OK,
            &ListAvailabilityResponse {
                entries: payloads,
                total,
                limit: response_limit,
                offset: response_offset,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacyListAvailabilityResponse {
                entries: payloads,
                total,
                limit: response_limit,
                offset: response_offset,
            },
        )
    }
}

async fn list_availability_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    handle_list_availability(service, auth_user, raw_query, false).await
}

async fn list_availability_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    handle_list_availability(service, auth_user, raw_query, true).await
}

async fn handle_set_availability(
    service: Arc<ShiftService>,
    auth_user: AuthUser,
    request: Request,
    versioned: bool,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: FlexibleSetAvailabilityBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let staff_id = req.staff_id.unwrap_or(0);
    let start_time = req.start_time.unwrap_or_default();
    let end_time = req.end_time.unwrap_or_default();
    let specific_date = req.specific_date.unwrap_or_default();
    if versioned {
        let mut violations = Vec::new();
        match req.staff_id {
            None => violations.push("staff_id is required".to_string()),
            Some(value) if value <= 0 => {
                violations.push("staff_id must be greater than 0".to_string())
            }
            Some(_) => {}
        }
        if let Some(day) = req.day_of_week {
            if day < 0 {
                violations.push("day_of_week must be greater than or equal to 0".to_string());
            }
            if day > 6 {
                violations.push("day_of_week must be less than or equal to 6".to_string());
            }
        }
        if start_time.is_empty() {
            violations.push("start_time is required".to_string());
        }
        if end_time.is_empty() {
            violations.push("end_time is required".to_string());
        }
        if !violations.is_empty() {
            return validation_error_response(violations);
        }
    }
    if staff_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "staff_id is required");
    }
    if start_time.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "start_time is required");
    }
    if end_time.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "end_time is required");
    }
    if req.day_of_week.is_none() == specific_date.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "exactly one of day_of_week and specific_date must be set",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let entry = AvailabilityRecord {
        id: req.id.unwrap_or(0),
        owner_id: 0,
        business_id: 0,
        staff_id,
        day_of_week: req.day_of_week.unwrap_or(NO_DAY_OF_WEEK),
        specific_date,
        start_time,
        end_time,
        is_available: req.is_available.unwrap_or(true),
        created_at: None,
        updated_at: None,
    };
    let saved = match service
        .set_availability(&auth_user, business_id, auth_user.user_id, entry)
        .await
    {
        Ok(value) => value,
        Err(error) => return availability_error(error, "save availability"),
    };
    let payload = availability_payload(saved);
    if versioned {
        json_response(
            StatusCode::OK,
            &SetAvailabilityResponse {
                entry: Some(Box::new(payload)),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacySetAvailabilityResponse {
                entry: Some(Box::new(payload)),
            },
        )
    }
}

async fn set_availability_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    handle_set_availability(service, auth_user, request, false).await
}

async fn set_availability_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    handle_set_availability(service, auth_user, request, true).await
}

async fn delete_availability_legacy(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut id = if is_blank(&bytes) {
        match parse_query_i64(raw_query.as_deref(), "id") {
            Ok(value) => value,
            Err(response) => return response,
        }
    } else {
        let body: LegacyIdBody = match decode_query_body(&bytes) {
            Ok(value) => value,
            Err(response) => return response,
        };
        body.id
    };
    if id <= 0 {
        let path_id = first_query_value(raw_query.as_deref(), "id")
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);
        id = path_id;
        if id <= 0 {
            return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
        }
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .delete_availability(&auth_user, business_id, auth_user.user_id, id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(error) => availability_error(error, "delete availability"),
    }
}

async fn delete_availability_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let path_id = match raw_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid path parameter id: must be an integer",
            )
        }
    };
    if path_id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .delete_availability(&auth_user, business_id, auth_user.user_id, path_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteAvailabilityResponse { success: true },
        ),
        Err(error) => availability_error(error, "delete availability"),
    }
}

fn break_caller(auth_user: &AuthUser) -> Result<bool, Response> {
    if auth_user.user_id <= 0 || !auth_user.has_app_access(APP_HR) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    let can_manage = auth_user.is_business_admin()
        || auth_user.has_app_permission(APP_HR, "hr:schedules:manage")
        || auth_user.has_app_permission(APP_HR, "hr:employees:manage");
    Ok(can_manage)
}

fn break_error(error: ShiftError, op: &str) -> Response {
    match error {
        ShiftError::PermissionDenied => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        ShiftError::BreakNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Break not found")
        }
        ShiftError::BreakAlreadyOpen => {
            onekit_error_response(StatusCode::CONFLICT, "Break is already in progress")
        }
        ShiftError::BreakAlreadyEnded => {
            onekit_error_response(StatusCode::CONFLICT, "Break has already ended")
        }
        ShiftError::InvalidBreakType => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.message())
        }
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to {op}"),
        ),
    }
}

async fn list_breaks(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let can_manage = match break_caller(&auth_user) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let breaks = match service
        .list_breaks(business_id, auth_user.user_id, can_manage, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(error) => return break_error(error, "list breaks"),
    };
    json_response(
        StatusCode::OK,
        &LegacyListBreaksResponse {
            breaks: breaks.into_iter().map(break_payload).collect(),
        },
    )
}

async fn start_break(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: BreakStartBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(error) = crate::domain::normalize_break_type(&req.break_type) {
        return break_error(error, "start break");
    }
    let can_manage = match break_caller(&auth_user) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .start_break(
            business_id,
            auth_user.user_id,
            can_manage,
            StartBreakInput {
                employee_id: req.employee_id,
                staff_id: req.staff_id,
                staff_name: req.staff_name,
                break_type: req.break_type,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => return break_error(error, "start break"),
    };
    json_response(
        StatusCode::OK,
        &BreakEnvelope {
            break_record: break_payload(created),
        },
    )
}

async fn end_break(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let _body: BreakEndBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let break_id = match raw_id.parse::<i64>() {
        Ok(value) if value > 0 => value,
        _ => return onekit_error_response(StatusCode::BAD_REQUEST, "invalid break id"),
    };
    let can_manage = match break_caller(&auth_user) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let ended = match service
        .end_break(business_id, auth_user.user_id, break_id, can_manage)
        .await
    {
        Ok(value) => value,
        Err(error) => return break_error(error, "end break"),
    };
    json_response(
        StatusCode::OK,
        &EndBreakResponse {
            break_record: break_payload(ended),
            success: true,
        },
    )
}

async fn list_shifts_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut location_id = 0i64;
    if first_query_value(raw_query.as_deref(), "location_id").is_some() {
        location_id = match parse_query_i64(raw_query.as_deref(), "location_id") {
            Ok(value) => value,
            Err(response) => return response,
        };
    }
    let mut staff_id = 0i64;
    if first_query_value(raw_query.as_deref(), "staff_id").is_some() {
        staff_id = match parse_query_i64(raw_query.as_deref(), "staff_id") {
            Ok(value) => value,
            Err(response) => return response,
        };
    }
    let date = first_query_value(raw_query.as_deref(), "date").unwrap_or_default();
    let kind = first_query_value(raw_query.as_deref(), "kind").unwrap_or_default();
    let mut limit = 0i32;
    if first_query_value(raw_query.as_deref(), "limit").is_some() {
        limit = match parse_query_i32(raw_query.as_deref(), "limit") {
            Ok(value) => value,
            Err(response) => return response,
        };
    }
    let mut offset = 0i32;
    if first_query_value(raw_query.as_deref(), "offset").is_some() {
        offset = match parse_query_i32(raw_query.as_deref(), "offset") {
            Ok(value) => value,
            Err(response) => return response,
        };
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !matches!(kind.as_str(), "" | "template" | "attendance") {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "kind must be either template or attendance",
        );
    }
    if limit <= 0 {
        limit = DEFAULT_LIST_LIMIT;
    }
    if limit > MAX_LIST_LIMIT {
        limit = MAX_LIST_LIMIT;
    }
    let (shifts, total) = match service
        .list_shifts(
            business_id,
            ListShiftsParams {
                limit,
                offset,
                staff_id,
                date,
                location_id,
                kind,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list shifts",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListShiftsResponse {
            shifts: shifts.into_iter().map(shift_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

async fn create_shift_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateShiftRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.start_time.is_empty() {
        violations.push("start_time is required".to_string());
    }
    if req.end_time.is_empty() {
        violations.push("end_time is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let location_id = req.location_id.unwrap_or(0);
    let staff_id = req.staff_id.unwrap_or(0);
    let name = req.name.unwrap_or_default();
    let date = req.date.unwrap_or_default();
    let status = req.status.unwrap_or_default();
    let color = req.color.unwrap_or_default();
    let (start_time, end_time, date, status) = match validate_create_shift(
        location_id,
        &name,
        &req.start_time,
        &req.end_time,
        &color,
        staff_id,
        &date,
        &status,
    ) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_shift(
            business_id,
            ShiftRecord {
                location_id,
                name,
                start_time,
                end_time,
                color,
                staff_id,
                department_id: req.department_id.unwrap_or(0),
                date,
                break_duration_minutes: req.break_duration_minutes.unwrap_or(0),
                status,
                notes: req.notes.unwrap_or_default(),
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => return shift_create_error(error),
    };
    json_response(
        StatusCode::OK,
        &CreateShiftResponse {
            shift: Some(Box::new(shift_payload(created))),
        },
    )
}

async fn update_shift_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateShiftRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "id is required");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let updated = match service
        .update_shift(
            business_id,
            ShiftRecord {
                id: req.id,
                location_id: req.location_id.unwrap_or(0),
                name: req.name.unwrap_or_default(),
                start_time: req.start_time.unwrap_or_default(),
                end_time: req.end_time.unwrap_or_default(),
                color: req.color.unwrap_or_default(),
                department_id: req.department_id.unwrap_or(0),
                date: req.date.unwrap_or_default(),
                break_duration_minutes: req.break_duration_minutes.unwrap_or(0),
                status: req.status.unwrap_or_default(),
                notes: req.notes.unwrap_or_default(),
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) => return shift_update_error(error),
    };
    json_response(
        StatusCode::OK,
        &UpdateShiftResponse {
            shift: Some(Box::new(shift_payload(updated))),
        },
    )
}

async fn delete_shift_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let id = match parse_query_i64(raw_query.as_deref(), "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete_shift(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &DeleteShiftResponse { success: true }),
        Err(ShiftError::ShiftNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Shift not found")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete shift")
        }
    }
}

#[derive(Default, Deserialize)]
struct CreateAssignmentV1Body {
    #[serde(default, rename = "employee_id")]
    employee_id: Option<String>,
    #[serde(default, rename = "shift_id")]
    shift_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    date: String,
}

async fn create_assignment_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateAssignmentV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match req.employee_id.as_deref() {
        None => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => Some(value),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let shift_id = match req.shift_id.as_deref() {
        None => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => Some(value),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let mut violations = Vec::new();
    match employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match shift_id {
        None => violations.push("shift_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("shift_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    if req.date.is_empty() {
        violations.push("date is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let employee_id = employee_id.unwrap_or(0);
    let shift_id = shift_id.unwrap_or(0);
    if employee_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if shift_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "shift_id is required");
    }
    if parse_date_strict(&req.date).is_none() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    handle_create_assignment(&service, business_id, employee_id, shift_id, req.date, true).await
}

async fn get_roster_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_location_id): Path<String>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let location_id = match raw_location_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid path parameter location_id: must be an integer",
            )
        }
    };
    let week_start = first_query_value(raw_query.as_deref(), "week_start").unwrap_or_default();
    let mut violations = Vec::new();
    if location_id <= 0 {
        violations.push("location_id must be greater than 0".to_string());
    }
    if week_start.is_empty() {
        violations.push("week_start is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (assignments, conflicts) = match service
        .get_roster(
            business_id,
            RosterParams {
                location_id,
                week_start,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get roster")
        }
    };
    json_response(
        StatusCode::OK,
        &GetRosterResponse {
            assignments: assignments.into_iter().map(assignment_payload).collect(),
            conflicts: conflicts
                .into_iter()
                .map(|conflict| conflict.description)
                .collect(),
        },
    )
}

#[derive(Default, Deserialize)]
struct PublishRosterV1Body {
    #[serde(default, rename = "location_id")]
    location_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    week_start: String,
}

async fn publish_roster_v1(
    State(service): State<Arc<ShiftService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: PublishRosterV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let location_id = match req.location_id.as_deref() {
        None => 0,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    if req.week_start.is_empty() {
        return validation_error_response(vec!["week_start is required".to_string()]);
    }
    let business_id = match shift_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .publish_roster(business_id, location_id, &req.week_start)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to publish roster",
        );
    }
    json_response(StatusCode::OK, &PublishRosterResponse { success: true })
}
