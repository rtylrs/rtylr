use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch};
use axum::{Extension, Router};
use chrono::Duration;
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::{Deserialize, Deserializer, Serialize};
use voxie_contracts::contracts::hr::time_entry::v1::types::{
    ApproveTimesheetBody, ApproveTimesheetResponse, CreateTimeEntryResponse,
    ListTimeEntriesResponse as ContractListTimeEntriesResponse,
    ListTimesheetsResponse as ContractListTimesheetsResponse, MarkTimeEntriesInvoicedBody,
    MarkTimeEntriesInvoicedResponse, SubmitTimesheetResponse, TimeEntryPayload, TimesheetPayload,
};

use crate::application::TimeService;
use crate::domain::{
    parse_date_strict, ListTimeEntriesParams, ListTimesheetsParams, TimeEntryPatch,
    TimeEntryRecord, TimeError, TimesheetRecord,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn de_opt_i64_time_flexible<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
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
        Some(serde_json::Value::String(text)) => text
            .trim()
            .parse::<i64>()
            .map(Some)
            .map_err(serde::de::Error::custom),
        _ => Err(serde::de::Error::custom("invalid integer")),
    }
}

#[derive(Default, Deserialize)]
struct LegacyCreateTimeEntryBody {
    #[serde(default, deserialize_with = "de_opt_i64_time_flexible")]
    employee_id: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64_time_flexible")]
    project_id: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64_time_flexible")]
    task_id: Option<i64>,
    #[serde(default, deserialize_with = "de_opt_i64_time_flexible")]
    category_id: Option<i64>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    duration_minutes: Option<i32>,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    is_billable: Option<bool>,
    #[serde(default)]
    source: Option<String>,
}

#[derive(Default, Deserialize)]
struct LegacyUpdateTimeEntryBody {
    #[serde(default)]
    employee_id: Option<i64>,
    #[serde(default)]
    project_id: Option<i64>,
    #[serde(default)]
    task_id: Option<i64>,
    #[serde(default)]
    category_id: Option<i64>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    duration_minutes: Option<i32>,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    is_billable: Option<bool>,
    #[serde(default)]
    source: Option<String>,
}

#[derive(Default, Deserialize)]
struct LegacyMarkInvoicedBody {
    #[serde(default, rename = "entry_ids")]
    entry_ids: Option<Vec<i64>>,
    #[serde(default, rename = "invoice_id")]
    invoice_id: Option<i64>,
}

#[derive(Default, Deserialize)]
struct RejectTimesheetBody {
    #[serde(default, deserialize_with = "null_default")]
    rejection_reason: String,
}

#[derive(Default, Deserialize)]
struct SubmitTimesheetV1Body {
    #[serde(default, rename = "timesheet_id")]
    timesheet_id: Option<String>,
}

#[derive(Default, Deserialize)]
struct CreateTimeEntryV1Body {
    #[serde(default)]
    employee_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    task_id: Option<String>,
    #[serde(default)]
    category_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    date: String,
    #[serde(default)]
    duration_minutes: Option<i32>,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    description: String,
    #[serde(default)]
    is_billable: Option<bool>,
    #[serde(default, deserialize_with = "null_default")]
    source: String,
}

#[derive(Serialize)]
struct LegacyListTimeEntriesResponse {
    entries: Vec<TimeEntryPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct EntryEnvelope {
    entry: Option<Box<TimeEntryPayload>>,
}

#[derive(Serialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(Serialize)]
struct LegacyListTimesheetsResponse {
    timesheets: Vec<TimesheetPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct TimesheetEnvelope {
    timesheet: Option<Box<TimesheetPayload>>,
}

#[derive(Serialize)]
struct LegacyMarkInvoicedResponse {
    marked_count: i32,
    skipped_count: i32,
}

pub fn router(service: Arc<TimeService>) -> Router {
    Router::new()
        .route(
            "/hr/time-entries",
            get(list_time_entries_legacy).post(create_time_entry_legacy),
        )
        .route(
            "/hr/time-entries/mark-invoiced",
            patch(mark_invoiced_legacy),
        )
        .route(
            "/hr/time-entries/{id}",
            axum::routing::put(update_time_entry_legacy).delete(delete_time_entry_legacy),
        )
        .route("/hr/timesheets", get(list_timesheets_legacy))
        .route("/hr/timesheets/current", get(get_current_timesheet))
        .route("/hr/timesheets/{id}", get(get_timesheet_by_id))
        .route(
            "/hr/timesheets/{id}/submit",
            axum::routing::post(submit_timesheet_legacy),
        )
        .route(
            "/hr/timesheets/{id}/approve",
            axum::routing::post(approve_timesheet_legacy),
        )
        .route(
            "/hr/timesheets/{id}/reject",
            axum::routing::post(reject_timesheet_legacy),
        )
        .route(
            "/hr/time-entry/v1/time-entries",
            get(list_time_entries_v1).post(create_time_entry_v1),
        )
        .route(
            "/hr/time-entry/v1/time-entries/mark-invoiced",
            patch(mark_invoiced_v1),
        )
        .route(
            "/hr/time-entry/v1/timesheets",
            get(list_timesheets_v1).post(submit_timesheet_v1),
        )
        .route(
            "/hr/time-entry/v1/timesheets/{id}/approve",
            patch(approve_timesheet_v1),
        )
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

fn decode_optional_json<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<T>, Response> {
    if is_blank(bytes) || is_null(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<T>(bytes)
        .map(Some)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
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

async fn resolve_business(service: &TimeService, auth_user: &AuthUser) -> Result<i64, Response> {
    require_authenticated(auth_user)?;
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn zero_unix() -> i64 {
    -62_135_596_800
}

fn unix_opt(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or_else(zero_unix)
}

fn time_entry_payload(record: TimeEntryRecord) -> TimeEntryPayload {
    TimeEntryPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        project_id: if record.project_id != 0 {
            Some(record.project_id)
        } else {
            None
        },
        task_id: if record.task_id != 0 {
            Some(record.task_id)
        } else {
            None
        },
        category_id: if record.category_id != 0 {
            Some(record.category_id)
        } else {
            None
        },
        date: record.date,
        duration_minutes: record.duration_minutes,
        start_time: if record.start_time.is_empty() {
            None
        } else {
            Some(record.start_time)
        },
        end_time: if record.end_time.is_empty() {
            None
        } else {
            Some(record.end_time)
        },
        description: record.description,
        is_billable: record.is_billable,
        status: record.status,
        rejection_reason: if record.rejection_reason.is_empty() {
            None
        } else {
            Some(record.rejection_reason)
        },
        approved_by: if record.approved_by != 0 {
            Some(record.approved_by)
        } else {
            None
        },
        source: record.source,
        created_at: unix_opt(record.created_at),
        updated_at: unix_opt(record.updated_at),
    }
}

fn timesheet_payload(record: TimesheetRecord, entries: Vec<TimeEntryPayload>) -> TimesheetPayload {
    TimesheetPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        period_start: record.period_start,
        period_end: record.period_end,
        status: record.status,
        current_approval_level: record.current_approval_level,
        submitted_at: record.submitted_at.map(|time| time.and_utc().timestamp()),
        total_minutes: record.total_minutes,
        entries,
        created_at: unix_opt(record.created_at),
        updated_at: unix_opt(record.updated_at),
    }
}

fn parse_path_id(raw: &str, message: &str) -> Result<i64, Response> {
    raw.parse::<i64>()
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, message))
}

fn parse_encoded_opt(raw: &Option<String>) -> Result<Option<i64>, Response> {
    match raw {
        None => Ok(None),
        Some(value) => value
            .parse::<i64>()
            .map(Some)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn parse_bool_go(value: &str) -> Option<bool> {
    match value {
        "1" | "t" | "T" | "TRUE" | "true" | "True" => Some(true),
        "0" | "f" | "F" | "FALSE" | "false" | "False" => Some(false),
        _ => None,
    }
}

fn optional_query_i64(raw: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    if first_query_value(raw, key).is_none() {
        return Ok(None);
    }
    parse_query_i64(raw, key).map(Some)
}

fn optional_query_bool(raw: Option<&str>, key: &str) -> Result<Option<bool>, Response> {
    let Some(value) = first_query_value(raw, key) else {
        return Ok(None);
    };
    parse_bool_go(&value).map(Some).ok_or_else(|| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid query parameter {key}: must be a boolean"),
        )
    })
}

fn optional_query_bool_strict(raw: Option<&str>, key: &str) -> Result<Option<bool>, Response> {
    let Some(value) = first_query_value(raw, key) else {
        return Ok(None);
    };
    match value.as_str() {
        "true" => Ok(Some(true)),
        "false" => Ok(Some(false)),
        _ => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid query parameter {key}: must be true or false"),
        )),
    }
}

#[derive(Default)]
struct ListTimeEntriesQuery {
    employee_id: Option<i64>,
    date: String,
    from_date: Option<String>,
    to_date: Option<String>,
    project_id: Option<i64>,
    is_billable: Option<bool>,
    status: Option<String>,
    limit: i32,
    offset: i32,
    period_start: String,
    period_end: String,
}

async fn handle_list_time_entries(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    query: ListTimeEntriesQuery,
    versioned: bool,
) -> Response {
    let mut from_date = query.from_date;
    let mut to_date = query.to_date;
    if from_date.is_none() && to_date.is_none() {
        if !query.period_start.is_empty() || !query.period_end.is_empty() {
            if !query.period_start.is_empty() {
                from_date = Some(query.period_start);
            }
            if !query.period_end.is_empty() {
                to_date = Some(query.period_end);
            }
        } else if !query.date.is_empty() {
            let Some(day) = parse_date_strict(&query.date) else {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid date format");
            };
            let start = day.format("%Y-%m-%d").to_string();
            let end = (day + Duration::days(6)).format("%Y-%m-%d").to_string();
            from_date = Some(start);
            to_date = Some(end);
        }
    }
    let mut limit = query.limit;
    let mut offset = query.offset;
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (entries, total) = match service
        .list_time_entries(
            business_id,
            ListTimeEntriesParams {
                employee_id: query.employee_id,
                from_date,
                to_date,
                project_id: query.project_id,
                is_billable: query.is_billable,
                status: query.status,
                limit,
                offset,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list time entries",
            )
        }
    };
    let payloads: Vec<TimeEntryPayload> = entries.into_iter().map(time_entry_payload).collect();
    if versioned {
        json_response(
            StatusCode::OK,
            &ContractListTimeEntriesResponse {
                entries: payloads,
                total,
                limit,
                offset,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacyListTimeEntriesResponse {
                entries: payloads,
                total,
                limit,
                offset,
            },
        )
    }
}

async fn list_time_entries_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let query = match parse_legacy_time_entries_query(raw_query.as_deref()) {
        Ok(value) => value,
        Err(response) => return response,
    };
    handle_list_time_entries(service, auth_user, query, false).await
}

fn parse_legacy_time_entries_query(
    raw_query: Option<&str>,
) -> Result<ListTimeEntriesQuery, Response> {
    let employee_id = optional_query_i64(raw_query, "employee_id")?;
    let date = first_query_value(raw_query, "date").unwrap_or_default();
    let from_date = first_query_value(raw_query, "from_date");
    let to_date = first_query_value(raw_query, "to_date");
    let project_id = optional_query_i64(raw_query, "project_id")?;
    let is_billable = optional_query_bool(raw_query, "is_billable")?;
    let status = first_query_value(raw_query, "status");
    let limit = parse_query_i32(raw_query, "limit")?;
    let offset = parse_query_i32(raw_query, "offset")?;
    let period_start = first_query_value(raw_query, "period_start").unwrap_or_default();
    let period_end = first_query_value(raw_query, "period_end").unwrap_or_default();
    Ok(ListTimeEntriesQuery {
        employee_id,
        date,
        from_date,
        to_date,
        project_id,
        is_billable,
        status,
        limit,
        offset,
        period_start,
        period_end,
    })
}

async fn list_time_entries_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let date = first_query_value(raw_query.as_deref(), "date").unwrap_or_default();
    let from_date = first_query_value(raw_query.as_deref(), "from_date");
    let to_date = first_query_value(raw_query.as_deref(), "to_date");
    let project_id = match optional_query_i64(raw_query.as_deref(), "project_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let is_billable = match optional_query_bool_strict(raw_query.as_deref(), "is_billable") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status");
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    handle_list_time_entries(
        service,
        auth_user,
        ListTimeEntriesQuery {
            employee_id,
            date,
            from_date,
            to_date,
            project_id,
            is_billable,
            status,
            limit,
            offset,
            ..Default::default()
        },
        true,
    )
    .await
}

fn create_entry_error(error: TimeError) -> Response {
    match error {
        TimeError::TimeEntryAccessDenied => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        TimeError::InvalidDuration => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Duration must be greater than 0")
        }
        TimeError::DateInLockedPeriod => {
            onekit_error_response(StatusCode::CONFLICT, "Cannot add entry to a locked period")
        }
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create time entry",
        ),
    }
}

async fn handle_create_time_entry(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    entry: TimeEntryRecord,
    versioned: bool,
) -> Response {
    if entry.employee_id <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "employee_id must be greater than 0",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let created = match service
        .create_time_entry(&auth_user, business_id, auth_user.user_id, entry)
        .await
    {
        Ok(value) => value,
        Err(error) => return create_entry_error(error),
    };
    let payload = Some(Box::new(time_entry_payload(created)));
    if versioned {
        json_response(StatusCode::OK, &CreateTimeEntryResponse { entry: payload })
    } else {
        json_response(StatusCode::OK, &EntryEnvelope { entry: payload })
    }
}

async fn create_time_entry_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyCreateTimeEntryBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = req.employee_id.unwrap_or(0);
    let duration_minutes = req.duration_minutes.unwrap_or(0);
    let date = req.date.unwrap_or_default();
    if employee_id <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "employee_id must be greater than 0",
        );
    }
    if duration_minutes <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "duration_minutes must be greater than 0",
        );
    }
    if date.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date is required");
    }
    if parse_date_strict(&date).is_none() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    handle_create_time_entry(
        service,
        auth_user,
        TimeEntryRecord {
            employee_id,
            project_id: req.project_id.unwrap_or(0),
            task_id: req.task_id.unwrap_or(0),
            category_id: req.category_id.unwrap_or(0),
            date,
            duration_minutes,
            start_time: req.start_time.unwrap_or_default(),
            end_time: req.end_time.unwrap_or_default(),
            description: req.description.unwrap_or_default(),
            is_billable: req.is_billable.unwrap_or(false),
            source: req.source.unwrap_or_default(),
            ..Default::default()
        },
        false,
    )
    .await
}

async fn create_time_entry_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTimeEntryV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match parse_encoded_opt(&req.employee_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let project_id = match parse_encoded_opt(&req.project_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let task_id = match parse_encoded_opt(&req.task_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let category_id = match parse_encoded_opt(&req.category_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match employee_id {
        None => violations.push("employee_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("employee_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.date.is_empty() {
        violations.push("date is required".to_string());
    }
    match req.duration_minutes {
        None => violations.push("duration_minutes is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("duration_minutes must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.description.is_empty() {
        violations.push("description is required".to_string());
    }
    if req.source.is_empty() {
        violations.push("source is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if parse_date_strict(&req.date).is_none() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    let entry = TimeEntryRecord {
        employee_id: employee_id.unwrap_or(0),
        project_id: project_id.unwrap_or(0),
        task_id: task_id.unwrap_or(0),
        category_id: category_id.unwrap_or(0),
        date: req.date,
        duration_minutes: req.duration_minutes.unwrap_or(0),
        start_time: req.start_time.unwrap_or_default(),
        end_time: req.end_time.unwrap_or_default(),
        description: req.description,
        is_billable: req.is_billable.unwrap_or(false),
        source: req.source,
        ..Default::default()
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    handle_create_time_entry(service, auth_user, entry, true).await
}

async fn update_time_entry_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUpdateTimeEntryBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Some(employee_id) = req.employee_id {
        if employee_id <= 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "employee_id must be greater than 0",
            );
        }
    }
    if let Some(duration) = req.duration_minutes {
        if duration <= 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "duration_minutes must be greater than 0",
            );
        }
    }
    if let Some(date) = &req.date {
        if parse_date_strict(date).is_none() {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "date must be in YYYY-MM-DD format",
            );
        }
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let id = match parse_path_id(&raw_id, "Invalid time entry id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let updated = match service
        .update_time_entry(
            &auth_user,
            business_id,
            auth_user.user_id,
            id,
            TimeEntryPatch {
                employee_id: req.employee_id,
                project_id: req.project_id,
                task_id: req.task_id,
                category_id: req.category_id,
                date: req.date,
                duration_minutes: req.duration_minutes,
                start_time: req.start_time,
                end_time: req.end_time,
                description: req.description,
                is_billable: req.is_billable,
                source: req.source,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(TimeError::TimeEntryAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(TimeError::InvalidDuration) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Duration must be greater than 0",
            )
        }
        Err(TimeError::DateInLockedPeriod) => {
            return onekit_error_response(
                StatusCode::CONFLICT,
                "Cannot add entry to a locked period",
            )
        }
        Err(TimeError::TimeEntryNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Time entry not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update time entry",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &EntryEnvelope {
            entry: Some(Box::new(time_entry_payload(updated))),
        },
    )
}

async fn delete_time_entry_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id, "Invalid time entry id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .delete_time_entry(&auth_user, business_id, auth_user.user_id, id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &SuccessResponse { success: true }),
        Err(TimeError::TimeEntryAccessDenied) => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(TimeError::TimeEntryNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Time entry not found")
        }
        Err(TimeError::DateInLockedPeriod) => onekit_error_response(
            StatusCode::CONFLICT,
            "Cannot delete an entry in a locked period",
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete time entry",
        ),
    }
}

fn validate_mark_invoiced(invoice_id: i64, entry_ids: &[i64]) -> Result<(), Response> {
    if invoice_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invoice_id must be positive",
        ));
    }
    if entry_ids.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "entry_ids must not be empty",
        ));
    }
    if entry_ids.len() > 500 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "entry_ids exceeds the batch limit of 500",
        ));
    }
    for id in entry_ids {
        if *id <= 0 {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "entry_ids must all be positive",
            ));
        }
    }
    Ok(())
}

async fn handle_mark_invoiced(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    invoice_id: i64,
    entry_ids: Vec<i64>,
    versioned: bool,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (marked_count, skipped_count) = match service
        .mark_entries_invoiced(business_id, invoice_id, &entry_ids)
        .await
    {
        Ok(value) => value,
        Err(TimeError::InvoiceNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Invoice not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to mark time entries invoiced",
            )
        }
    };
    if versioned {
        json_response(
            StatusCode::OK,
            &MarkTimeEntriesInvoicedResponse {
                marked_count,
                skipped_count,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacyMarkInvoicedResponse {
                marked_count,
                skipped_count,
            },
        )
    }
}

async fn mark_invoiced_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyMarkInvoicedBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let invoice_id = req.invoice_id.unwrap_or(0);
    let entry_ids = req.entry_ids.unwrap_or_default();
    if let Err(response) = validate_mark_invoiced(invoice_id, &entry_ids) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    handle_mark_invoiced(service, auth_user, invoice_id, entry_ids, false).await
}

async fn mark_invoiced_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<MarkTimeEntriesInvoicedBody> = match decode_optional_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "invoice_id must be positive");
    };
    let mut violations = Vec::new();
    if body.entry_ids.is_empty() {
        violations.push("entry_ids must have at least 1 items".to_string());
    }
    match body.invoice_id {
        None => violations.push("invoice_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("invoice_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let invoice_id = body.invoice_id.unwrap_or(0);
    if let Err(response) = validate_mark_invoiced(invoice_id, &body.entry_ids) {
        return response;
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    handle_mark_invoiced(service, auth_user, invoice_id, body.entry_ids, true).await
}

async fn load_timesheet_entries(
    service: &TimeService,
    business_id: i64,
    timesheet: &TimesheetRecord,
) -> Result<Vec<TimeEntryPayload>, Response> {
    let mut records = Vec::new();
    let mut offset = 0i32;
    loop {
        let (page, total) = service
            .list_time_entries(
                business_id,
                ListTimeEntriesParams {
                    employee_id: Some(timesheet.employee_id),
                    from_date: Some(timesheet.period_start.clone()),
                    to_date: Some(timesheet.period_end.clone()),
                    limit: 100,
                    offset,
                    ..Default::default()
                },
            )
            .await
            .map_err(|_| {
                onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list timesheets",
                )
            })?;
        for entry in &page {
            if entry.timesheet_id == timesheet.id || entry.timesheet_id == 0 {
                records.push(time_entry_payload(entry.clone()));
            }
        }
        let next = offset as i64 + page.len() as i64;
        if page.is_empty() || next >= total {
            break;
        }
        if next > i64::from(i32::MAX) {
            return Err(onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list timesheets",
            ));
        }
        offset = next as i32;
    }
    Ok(records)
}

async fn handle_list_timesheets(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    employee_id: Option<i64>,
    status: Option<String>,
    mut limit: i32,
    mut offset: i32,
    versioned: bool,
) -> Response {
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (timesheets, total) = match service
        .list_timesheets_for_caller(
            &auth_user,
            business_id,
            auth_user.user_id,
            ListTimesheetsParams {
                employee_id,
                status,
                limit,
                offset,
            },
        )
        .await
    {
        Ok(value) => value,
        Err(TimeError::TimesheetAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list timesheets",
            )
        }
    };
    let mut payloads = Vec::with_capacity(timesheets.len());
    for timesheet in timesheets {
        let entries = match load_timesheet_entries(&service, business_id, &timesheet).await {
            Ok(value) => value,
            Err(response) => return response,
        };
        payloads.push(timesheet_payload(timesheet, entries));
    }
    if versioned {
        json_response(
            StatusCode::OK,
            &ContractListTimesheetsResponse {
                timesheets: payloads,
                total,
                limit,
                offset,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &LegacyListTimesheetsResponse {
                timesheets: payloads,
                total,
                limit,
                offset,
            },
        )
    }
}

async fn list_timesheets_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status");
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    handle_list_timesheets(
        service,
        auth_user,
        employee_id,
        status,
        limit,
        offset,
        false,
    )
    .await
}

async fn list_timesheets_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match optional_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status");
    handle_list_timesheets(service, auth_user, employee_id, status, 0, 0, true).await
}

async fn get_current_timesheet(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let employee_id = match parse_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let period_start = first_query_value(raw_query.as_deref(), "period_start").unwrap_or_default();
    let period_end = first_query_value(raw_query.as_deref(), "period_end").unwrap_or_default();
    if employee_id <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "employee_id must be greater than 0",
        );
    }
    if parse_date_strict(&period_start).is_none() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_start must be in YYYY-MM-DD format",
        );
    }
    if parse_date_strict(&period_end).is_none() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_end must be in YYYY-MM-DD format",
        );
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let timesheet = match service
        .get_or_create_timesheet_for_caller(
            &auth_user,
            business_id,
            auth_user.user_id,
            employee_id,
            &period_start,
            &period_end,
        )
        .await
    {
        Ok(value) => value,
        Err(TimeError::TimesheetAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get timesheet",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &TimesheetEnvelope {
            timesheet: Some(Box::new(timesheet_payload(timesheet, Vec::new()))),
        },
    )
}

async fn get_timesheet_by_id(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id, "Invalid timesheet id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let timesheet = match service
        .get_timesheet_for_caller(&auth_user, business_id, auth_user.user_id, id)
        .await
    {
        Ok(value) => value,
        Err(TimeError::TimesheetAccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(TimeError::TimesheetNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Timesheet not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get timesheet",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &TimesheetEnvelope {
            timesheet: Some(Box::new(timesheet_payload(timesheet, Vec::new()))),
        },
    )
}

async fn handle_submit_timesheet(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    id: i64,
) -> Result<TimesheetRecord, Response> {
    let business_id = resolve_business(&service, &auth_user).await?;
    service
        .submit_timesheet_for_caller(&auth_user, business_id, auth_user.user_id, id)
        .await
        .map_err(|error| match error {
            TimeError::TimesheetAlreadySubmitted => {
                onekit_error_response(StatusCode::CONFLICT, "Timesheet already submitted")
            }
            TimeError::TimesheetNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Timesheet not found")
            }
            TimeError::TimesheetAccessDenied => {
                onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to submit timesheet",
            ),
        })
}

async fn submit_timesheet_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id, "Invalid timesheet id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match handle_submit_timesheet(service, auth_user, id).await {
        Ok(timesheet) => json_response(
            StatusCode::OK,
            &TimesheetEnvelope {
                timesheet: Some(Box::new(timesheet_payload(timesheet, Vec::new()))),
            },
        ),
        Err(response) => response,
    }
}

async fn submit_timesheet_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SubmitTimesheetV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let parsed_id = match req.timesheet_id.as_deref() {
        None | Some("") => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => Some(value),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let mut violations = Vec::new();
    match parsed_id {
        None => violations.push("timesheet_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("timesheet_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let id = parsed_id.unwrap_or(0);
    if id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "timesheet_id is required");
    }
    match handle_submit_timesheet(service, auth_user, id).await {
        Ok(_) => json_response(StatusCode::OK, &SubmitTimesheetResponse { success: true }),
        Err(response) => response,
    }
}

fn approve_error(error: TimeError) -> Response {
    match error {
        TimeError::TimesheetAccessDenied
        | TimeError::TimesheetApproverNotAllowed
        | TimeError::TimesheetSelfApproval => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        TimeError::TimesheetNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Timesheet not found")
        }
        TimeError::TimesheetNotPending => {
            onekit_error_response(StatusCode::CONFLICT, "Timesheet is not awaiting approval")
        }
        TimeError::ApprovalChainNotConfigured => onekit_error_response(
            StatusCode::PRECONDITION_FAILED,
            "Approval chain not configured for timesheets",
        ),
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to approve timesheet",
        ),
    }
}

fn reject_error(error: TimeError) -> Response {
    match error {
        TimeError::TimesheetAccessDenied
        | TimeError::TimesheetApproverNotAllowed
        | TimeError::TimesheetSelfApproval => {
            onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        TimeError::TimesheetNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Timesheet not found")
        }
        TimeError::TimesheetNotPending => {
            onekit_error_response(StatusCode::CONFLICT, "Timesheet is not awaiting rejection")
        }
        TimeError::ApprovalChainNotConfigured => onekit_error_response(
            StatusCode::PRECONDITION_FAILED,
            "Approval chain not configured for timesheets",
        ),
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to reject timesheet",
        ),
    }
}

async fn handle_approve_timesheet(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    id: i64,
) -> Result<TimesheetRecord, Response> {
    let business_id = resolve_business(&service, &auth_user).await?;
    service
        .approve_timesheet(&auth_user, business_id, id, auth_user.user_id)
        .await
        .map_err(approve_error)
}

async fn handle_reject_timesheet(
    service: Arc<TimeService>,
    auth_user: AuthUser,
    id: i64,
    reason: String,
) -> Result<TimesheetRecord, Response> {
    let business_id = resolve_business(&service, &auth_user).await?;
    service
        .reject_timesheet(&auth_user, business_id, id, auth_user.user_id, &reason)
        .await
        .map_err(reject_error)
}

async fn approve_timesheet_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id, "Invalid timesheet id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match handle_approve_timesheet(service, auth_user, id).await {
        Ok(timesheet) => json_response(
            StatusCode::OK,
            &TimesheetEnvelope {
                timesheet: Some(Box::new(timesheet_payload(timesheet, Vec::new()))),
            },
        ),
        Err(response) => response,
    }
}

async fn reject_timesheet_legacy(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: RejectTimesheetBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id, "Invalid timesheet id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match handle_reject_timesheet(service, auth_user, id, req.rejection_reason).await {
        Ok(timesheet) => json_response(
            StatusCode::OK,
            &TimesheetEnvelope {
                timesheet: Some(Box::new(timesheet_payload(timesheet, Vec::new()))),
            },
        ),
        Err(response) => response,
    }
}

async fn approve_timesheet_v1(
    State(service): State<Arc<TimeService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<ApproveTimesheetBody> = match decode_optional_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match raw_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "invalid path parameter id: must be an integer",
            )
        }
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let result = match body {
        Some(body) if !body.approved => {
            handle_reject_timesheet(
                service,
                auth_user,
                id,
                body.rejection_reason.unwrap_or_default(),
            )
            .await
        }
        _ => handle_approve_timesheet(service, auth_user, id).await,
    };
    match result {
        Ok(_) => json_response(StatusCode::OK, &ApproveTimesheetResponse { success: true }),
        Err(response) => response,
    }
}
