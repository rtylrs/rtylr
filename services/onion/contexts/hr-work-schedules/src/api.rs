use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i32, validation_error_response,
};
use serde::{Deserialize, Deserializer};
use voxie_contracts::contracts::hr::work_schedule::v1::types::{
    CreateWorkScheduleResponse, ListWorkSchedulesResponse, UpdateWorkScheduleResponse,
    WorkSchedulePayload,
};

use crate::application::WorkScheduleService;
use crate::domain::{
    decode_schedule_shape, encode_schedule_shape, ScheduleShape, WorkScheduleRecord,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const DEFAULT_LIST_LIMIT: i32 = 100;
const MAX_LIST_LIMIT: i32 = 500;

fn null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Default, Deserialize)]
struct CreateWorkScheduleBody {
    #[serde(default, deserialize_with = "null_default")]
    name: String,
    #[serde(default, deserialize_with = "null_default")]
    working_days: Vec<String>,
    #[serde(default, deserialize_with = "null_default")]
    start_time: String,
    #[serde(default, deserialize_with = "null_default")]
    end_time: String,
    #[serde(default)]
    break_minutes: Option<i32>,
    #[serde(default, deserialize_with = "null_default")]
    contracted_hours_per_week: f64,
    #[serde(default)]
    daily_ot_threshold_minutes: Option<i32>,
    #[serde(default)]
    weekly_ot_threshold_minutes: Option<i32>,
}

#[derive(Default, Deserialize)]
struct UpdateWorkScheduleBody {
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    working_days: Vec<String>,
    #[serde(default)]
    start_time: Option<String>,
    #[serde(default)]
    end_time: Option<String>,
    #[serde(default)]
    break_minutes: Option<i32>,
    #[serde(default)]
    contracted_hours_per_week: Option<f64>,
    #[serde(default)]
    daily_ot_threshold_minutes: Option<i32>,
    #[serde(default)]
    weekly_ot_threshold_minutes: Option<i32>,
}

pub fn router(service: Arc<WorkScheduleService>) -> Router {
    Router::new()
        .route(
            "/hr/work-schedule/v1/work-schedules",
            get(list_work_schedules).post(create_work_schedule),
        )
        .route(
            "/hr/work-schedule/v1/work-schedules/{id}",
            axum::routing::put(update_work_schedule),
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

async fn resolve_business(
    service: &WorkScheduleService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn zero_unix() -> i64 {
    -62_135_596_800
}

fn schedule_payload(record: WorkScheduleRecord) -> WorkSchedulePayload {
    let shape = decode_schedule_shape(&record.schedule_data);
    WorkSchedulePayload {
        id: record.id,
        owner_id: record.owner_id,
        name: record.name,
        working_days: shape.working_days,
        start_time: shape.start_time,
        end_time: shape.end_time,
        break_minutes: shape.break_minutes,
        contracted_hours_per_week: shape.contracted_hours_per_week,
        daily_ot_threshold_minutes: shape.daily_ot_threshold_minutes,
        weekly_ot_threshold_minutes: shape.weekly_ot_threshold_minutes,
        created_at: record
            .created_at
            .map(|time| time.and_utc().timestamp())
            .unwrap_or_else(zero_unix),
        updated_at: record
            .updated_at
            .map(|time| time.and_utc().timestamp())
            .unwrap_or_else(zero_unix),
    }
}

fn clamp_limit(requested: i32) -> i32 {
    if requested <= 0 {
        DEFAULT_LIST_LIMIT
    } else if requested > MAX_LIST_LIMIT {
        MAX_LIST_LIMIT
    } else {
        requested
    }
}

async fn list_work_schedules(
    State(service): State<Arc<WorkScheduleService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let requested_limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let requested_offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let limit = clamp_limit(requested_limit);
    let offset = if requested_offset < 0 {
        0
    } else {
        requested_offset
    };
    let schedules = match service.list(business_id, limit, offset).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list work schedules",
            )
        }
    };
    let total = if offset == 0 && schedules.len() < limit as usize {
        schedules.len() as i64
    } else {
        match service.count(business_id).await {
            Ok(total) => total,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list work schedules",
                )
            }
        }
    };
    json_response(
        StatusCode::OK,
        &ListWorkSchedulesResponse {
            schedules: schedules.into_iter().map(schedule_payload).collect(),
            total: total as i32,
        },
    )
}

async fn create_work_schedule(
    State(service): State<Arc<WorkScheduleService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateWorkScheduleBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };

    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.working_days.is_empty() {
        violations.push("working_days must have at least 1 items".to_string());
    }
    if req.start_time.is_empty() {
        violations.push("start_time is required".to_string());
    }
    if req.end_time.is_empty() {
        violations.push("end_time is required".to_string());
    }
    match req.break_minutes {
        None => violations.push("break_minutes is required".to_string()),
        Some(value) if value < 0 => {
            violations.push("break_minutes must be greater than or equal to 0".to_string())
        }
        _ => {}
    }
    if req.contracted_hours_per_week < 0.0 {
        violations.push("contracted_hours_per_week must be greater than or equal to 0".to_string());
    }
    match req.daily_ot_threshold_minutes {
        None => violations.push("daily_ot_threshold_minutes is required".to_string()),
        Some(value) if value < 0 => violations
            .push("daily_ot_threshold_minutes must be greater than or equal to 0".to_string()),
        _ => {}
    }
    match req.weekly_ot_threshold_minutes {
        None => violations.push("weekly_ot_threshold_minutes is required".to_string()),
        Some(value) if value < 0 => violations
            .push("weekly_ot_threshold_minutes must be greater than or equal to 0".to_string()),
        _ => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let schedule_data = match encode_schedule_shape(&ScheduleShape {
        working_days: req.working_days,
        start_time: req.start_time,
        end_time: req.end_time,
        break_minutes: req.break_minutes.unwrap_or_default(),
        contracted_hours_per_week: req.contracted_hours_per_week,
        daily_ot_threshold_minutes: req.daily_ot_threshold_minutes.unwrap_or_default(),
        weekly_ot_threshold_minutes: req.weekly_ot_threshold_minutes.unwrap_or_default(),
    }) {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create work schedule",
            )
        }
    };
    let created = match service
        .create(
            business_id,
            &WorkScheduleRecord {
                name: req.name,
                schedule_data,
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create work schedule",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateWorkScheduleResponse {
            schedule: Some(Box::new(schedule_payload(created))),
        },
    )
}

async fn update_work_schedule(
    State(service): State<Arc<WorkScheduleService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<UpdateWorkScheduleBody> = match decode_optional_json(&bytes) {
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
    let mut violations = Vec::new();
    if id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &body {
        if body.working_days.is_empty() {
            violations.push("body: working_days must have at least 1 items".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "body is required");
    };
    let schedule_data = match encode_schedule_shape(&ScheduleShape {
        working_days: body.working_days,
        start_time: body.start_time.unwrap_or_default(),
        end_time: body.end_time.unwrap_or_default(),
        break_minutes: body.break_minutes.unwrap_or_default(),
        contracted_hours_per_week: body.contracted_hours_per_week.unwrap_or_default(),
        daily_ot_threshold_minutes: body.daily_ot_threshold_minutes.unwrap_or_default(),
        weekly_ot_threshold_minutes: body.weekly_ot_threshold_minutes.unwrap_or_default(),
    }) {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update work schedule",
            )
        }
    };
    let updated = match service
        .update(
            business_id,
            &WorkScheduleRecord {
                id,
                name: body.name.unwrap_or_default(),
                schedule_data,
                ..Default::default()
            },
        )
        .await
    {
        Ok(value) => value,
        Err(error) if error == "work schedule not found" => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Work schedule not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update work schedule",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &UpdateWorkScheduleResponse {
            schedule: Some(Box::new(schedule_payload(updated))),
        },
    )
}
