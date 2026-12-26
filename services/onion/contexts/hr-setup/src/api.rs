use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_hr_core::domain::{CoreError, HrConfigRecord};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use serde::Serialize;
use serde_json::Value;
use voxie_contracts::contracts::hr::setup::v1::types::{
    CompleteSetupStepRequest, CompleteSetupStepResponse,
};

use crate::application::SetupService;
use crate::domain::{is_valid_step_key, HrConfigState};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

#[derive(Serialize)]
struct SetupStepPayload {
    step_key: String,
    completed_at: Option<i64>,
}

#[derive(Serialize)]
struct GetSetupStatusPayload {
    is_complete: bool,
    steps: Vec<SetupStepPayload>,
}

#[derive(Serialize)]
struct EmptyResponse {}

pub fn router(service: Arc<SetupService>) -> Router {
    Router::new()
        .route("/hr/setup/v1/steps", post(complete_setup_step))
        .route("/hr/setup/status", get(get_setup_status))
        .route(
            "/hr/setup/steps/{step_key}/complete",
            post(complete_setup_step_legacy),
        )
        .route(
            "/hr/config",
            axum::routing::get(get_hr_config).put(upsert_hr_config),
        )
        .with_state(service)
}

fn require_manage_permission(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || (!auth_user.has_app_permission(APP_HR, "hr:employees:manage")
            && !auth_user.is_business_admin())
        || !auth_user.has_any_app_scope(APP_HR)
    {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

async fn get_setup_status(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let (steps, is_complete) = match service.get_setup_status(business_id).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get setup status",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetSetupStatusPayload {
            is_complete,
            steps: steps
                .into_iter()
                .map(|step| SetupStepPayload {
                    step_key: step.step_key,
                    completed_at: step.completed_at.map(|time| time.and_utc().timestamp()),
                })
                .collect(),
        },
    )
}

async fn complete_setup_step_legacy(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(step_key): Path<String>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    if step_key.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "step_key is required");
    }
    if !is_valid_step_key(&step_key) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid step key");
    }
    if service
        .complete_setup_step(business_id, &step_key)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete setup step",
        );
    }
    json_response(StatusCode::OK, &EmptyResponse {})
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

async fn complete_setup_step(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CompleteSetupStepRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.step_key.is_empty() {
        return validation_error_response(vec!["step_key is required".to_string()]);
    }
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    if service
        .complete_setup_step(business_id, &req.step_key)
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to complete setup step",
        );
    }
    json_response(StatusCode::OK, &CompleteSetupStepResponse { step: None })
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero_i32(value: &i32) -> bool {
    *value == 0
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Serialize)]
struct HRConfigPayload {
    id: i64,
    owner_id: i64,
    time_tracking_model: String,
    setup_completed_at: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    company_name: String,
    #[serde(skip_serializing_if = "is_zero_i32")]
    fiscal_year_start_month: i32,
    #[serde(skip_serializing_if = "String::is_empty")]
    default_currency: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    default_timezone: String,
    #[serde(skip_serializing_if = "is_zero_i64")]
    default_work_schedule_id: i64,
    #[serde(skip_serializing_if = "is_false")]
    overtime_enabled: bool,
    #[serde(skip_serializing_if = "is_zero_f64")]
    overtime_multiplier: f64,
    #[serde(skip_serializing_if = "is_false")]
    directory_enabled: bool,
    work_week_start: String,
    #[serde(skip_serializing_if = "is_false")]
    payroll_enabled: bool,
    #[serde(skip_serializing_if = "is_false")]
    payroll_configured: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    payroll_period: String,
    created_at: i64,
    updated_at: i64,
}

#[derive(Serialize)]
struct GetHRConfigResponse {
    config: Option<HRConfigPayload>,
}

#[derive(Serialize)]
struct UpsertHRConfigResponse {
    config: Option<HRConfigPayload>,
}

fn unix_time(value: Option<chrono::NaiveDateTime>) -> i64 {
    value.map(|time| time.and_utc().timestamp()).unwrap_or(0)
}

fn to_config_payload(
    cfg: Option<&HrConfigState>,
    core_cfg: Option<&HrConfigRecord>,
) -> HRConfigPayload {
    let mut payload = HRConfigPayload {
        id: 0,
        owner_id: 0,
        time_tracking_model: "both".to_string(),
        setup_completed_at: None,
        company_name: String::new(),
        fiscal_year_start_month: 0,
        default_currency: String::new(),
        default_timezone: String::new(),
        default_work_schedule_id: 0,
        overtime_enabled: false,
        overtime_multiplier: 0.0,
        directory_enabled: false,
        work_week_start: "Monday".to_string(),
        payroll_enabled: false,
        payroll_configured: false,
        payroll_period: String::new(),
        created_at: 0,
        updated_at: 0,
    };
    if let Some(cfg) = cfg {
        payload.id = cfg.id;
        payload.owner_id = cfg.owner_id;
        payload.created_at = unix_time(cfg.created_at);
        payload.updated_at = unix_time(cfg.updated_at);
        if let Some(completed_at) = cfg.setup_completed_at {
            payload.setup_completed_at = Some(completed_at.and_utc().timestamp());
        }
    }
    if let Some(core) = core_cfg {
        if payload.id == 0 {
            payload.id = core.id;
        }
        if payload.owner_id == 0 {
            payload.owner_id = core.owner_id;
        }
        if payload.created_at == 0 {
            payload.created_at = unix_time(core.created_at);
        }
        if payload.updated_at == 0 {
            payload.updated_at = unix_time(core.updated_at);
        }
        payload.company_name = core.company_name.clone();
        payload.fiscal_year_start_month = core.fiscal_year_start_month;
        payload.default_currency = core.default_currency.clone();
        payload.default_timezone = core.default_timezone.clone();
        payload.default_work_schedule_id = core.default_work_schedule_id;
        payload.overtime_enabled = core.overtime_enabled;
        payload.overtime_multiplier = core.overtime_multiplier;
        payload.directory_enabled = core.directory_enabled;
        if let Some(day) = &core.work_week_start {
            payload.work_week_start.clone_from(day);
        }
    }
    payload
}

pub async fn get_hr_config(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let setup_cfg = match service.get_config_state(business_id).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get HR config",
            )
        }
    };
    let core_cfg = match service.core() {
        Some(core) => match core.get_hr_config(business_id).await {
            Ok(config) => Some(config),
            Err(CoreError::SetupNotComplete) => None,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to get HR config",
                )
            }
        },
        None => None,
    };
    let payroll_period = service.get_payroll_period(business_id).await.ok().flatten();
    if setup_cfg.is_none() && core_cfg.is_none() && payroll_period.is_none() {
        return json_response(StatusCode::OK, &GetHRConfigResponse { config: None });
    }
    let mut payload = to_config_payload(setup_cfg.as_ref(), core_cfg.as_ref());
    if let Some(period) = payroll_period {
        payload.payroll_enabled = true;
        payload.payroll_configured = true;
        payload.payroll_period = period;
    }
    json_response(
        StatusCode::OK,
        &GetHRConfigResponse {
            config: Some(payload),
        },
    )
}

#[derive(Debug, Default)]
struct UpsertPayload {
    setup_completed_at: Option<i64>,
    company_name: String,
    fiscal_year_start_month: i32,
    default_currency: String,
    default_timezone: String,
    default_work_schedule_id: i64,
    overtime_enabled: bool,
    overtime_multiplier: f64,
    directory_enabled: bool,
    work_week_start: String,
    present: std::collections::HashMap<&'static str, bool>,
    has_core_config_fields: bool,
}

const CORE_KEYS: [(&str, [&str; 2]); 9] = [
    ("work_week_start", ["work_week_start", "workWeekStart"]),
    ("company_name", ["company_name", "companyName"]),
    (
        "fiscal_year_start_month",
        ["fiscal_year_start_month", "fiscalYearStartMonth"],
    ),
    ("default_currency", ["default_currency", "defaultCurrency"]),
    ("default_timezone", ["default_timezone", "defaultTimezone"]),
    (
        "default_work_schedule_id",
        ["default_work_schedule_id", "defaultWorkScheduleId"],
    ),
    ("overtime_enabled", ["overtime_enabled", "overtimeEnabled"]),
    (
        "overtime_multiplier",
        ["overtime_multiplier", "overtimeMultiplier"],
    ),
    (
        "directory_enabled",
        ["directory_enabled", "directoryEnabled"],
    ),
];

fn field_string(fields: &serde_json::Map<String, Value>, key: &str) -> Result<String, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(String::new()),
        Some(Value::String(value)) => Ok(value.clone()),
        Some(_) => Err(()),
    }
}

fn field_bool(fields: &serde_json::Map<String, Value>, key: &str) -> Result<bool, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(value)) => Ok(*value),
        Some(_) => Err(()),
    }
}

fn field_i32(fields: &serde_json::Map<String, Value>, key: &str) -> Result<i32, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Number(number)) => number
            .as_i64()
            .and_then(|value| i32::try_from(value).ok())
            .ok_or(()),
        Some(_) => Err(()),
    }
}

fn field_f64(fields: &serde_json::Map<String, Value>, key: &str) -> Result<f64, ()> {
    match fields.get(key) {
        None | Some(Value::Null) => Ok(0.0),
        Some(Value::Number(number)) => number.as_f64().ok_or(()),
        Some(_) => Err(()),
    }
}

fn parse_optional_i64(raw: Option<&Value>) -> Result<Option<i64>, ()> {
    match raw {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed.parse::<i64>().map(Some).map_err(|_| ())
            }
        }
        Some(Value::Number(number)) => number.as_i64().map(Some).ok_or(()),
        Some(_) => Err(()),
    }
}

fn parse_upsert_payload(bytes: &[u8]) -> Result<UpsertPayload, Response> {
    let trimmed_empty = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        .is_none();
    if trimmed_empty {
        return Ok(UpsertPayload::default());
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))?;
    if value.is_null() {
        return Ok(UpsertPayload::default());
    }
    let Some(fields) = value.as_object() else {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid request",
        ));
    };
    let bad = || onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request");
    let mut payload = UpsertPayload::default();
    let setup_raw = if fields.contains_key("setup_completed_at") {
        fields.get("setup_completed_at")
    } else {
        fields.get("setupCompletedAt")
    };
    payload.setup_completed_at = parse_optional_i64(setup_raw).map_err(|_| bad())?;

    let get_str = |snake: &str, camel: &str| -> Result<String, Response> {
        let left = field_string(fields, snake).map_err(|_| bad())?;
        let right = field_string(fields, camel).map_err(|_| bad())?;
        Ok(if !left.is_empty() { left } else { right })
    };
    let get_i32 = |snake: &str, camel: &str| -> Result<i32, Response> {
        let left = field_i32(fields, snake).map_err(|_| bad())?;
        let right = field_i32(fields, camel).map_err(|_| bad())?;
        Ok(if left != 0 { left } else { right })
    };
    let get_f64 = |snake: &str, camel: &str| -> Result<f64, Response> {
        let left = field_f64(fields, snake).map_err(|_| bad())?;
        let right = field_f64(fields, camel).map_err(|_| bad())?;
        Ok(if left != 0.0 { left } else { right })
    };
    let get_bool = |snake: &str, camel: &str| -> Result<bool, Response> {
        let left = field_bool(fields, snake).map_err(|_| bad())?;
        let right = field_bool(fields, camel).map_err(|_| bad())?;
        Ok(left || right)
    };
    payload.company_name = get_str("company_name", "companyName")?;
    payload.fiscal_year_start_month = get_i32("fiscal_year_start_month", "fiscalYearStartMonth")?;
    payload.default_currency = get_str("default_currency", "defaultCurrency")?;
    payload.default_timezone = get_str("default_timezone", "defaultTimezone")?;
    let schedule_raw = if fields.contains_key("default_work_schedule_id") {
        fields.get("default_work_schedule_id")
    } else {
        fields.get("defaultWorkScheduleId")
    };
    payload.default_work_schedule_id = parse_optional_i64(schedule_raw)
        .map_err(|_| bad())?
        .unwrap_or(0);
    payload.overtime_enabled = get_bool("overtime_enabled", "overtimeEnabled")?;
    payload.overtime_multiplier = get_f64("overtime_multiplier", "overtimeMultiplier")?;
    payload.directory_enabled = get_bool("directory_enabled", "directoryEnabled")?;
    for (canonical, keys) in CORE_KEYS {
        let present = keys.iter().any(|key| fields.contains_key(*key));
        payload.present.insert(canonical, present);
        if present {
            payload.has_core_config_fields = true;
        }
    }
    if payload.core_field_present("work_week_start") {
        payload.work_week_start = get_str("work_week_start", "workWeekStart")?;
        if !matches!(payload.work_week_start.as_str(), "Monday" | "Sunday") {
            return Err(bad());
        }
    }
    Ok(payload)
}

impl UpsertPayload {
    fn core_field_present(&self, field: &str) -> bool {
        self.present.get(field).copied().unwrap_or(false)
    }
}

fn require_setup_manage(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || (!auth_user.has_app_permission(APP_HR, "hr:employees:manage")
            && !auth_user.is_business_admin())
        || !auth_user.has_any_app_scope(APP_HR)
    {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    Ok(())
}

pub async fn upsert_hr_config(
    State(service): State<Arc<SetupService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req = match parse_upsert_payload(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.core_field_present("company_name") {
        req.company_name = req.company_name.trim().to_string();
        if req.company_name.is_empty() {
            return onekit_error_response(StatusCode::BAD_REQUEST, "company_name is required");
        }
    }
    if let Err(response) = require_setup_manage(&auth_user) {
        return response;
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let mut core_cfg = None;
    if req.has_core_config_fields {
        let Some(core) = service.core() else {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "HR core configuration is unavailable",
            );
        };
        let current = match core.get_hr_config(business_id).await {
            Ok(config) => Some(config),
            Err(CoreError::SetupNotComplete) => None,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to update HR config",
                )
            }
        };
        let mut input = match current {
            Some(current) => HrConfigRecord {
                company_name: current.company_name,
                fiscal_year_start_month: current.fiscal_year_start_month,
                default_currency: current.default_currency,
                default_timezone: current.default_timezone,
                default_work_schedule_id: current.default_work_schedule_id,
                overtime_enabled: current.overtime_enabled,
                overtime_multiplier: current.overtime_multiplier,
                directory_enabled: current.directory_enabled,
                ..Default::default()
            },
            None => HrConfigRecord {
                company_name: String::new(),
                fiscal_year_start_month: 1,
                default_currency: "USD".to_string(),
                default_timezone: "UTC".to_string(),
                default_work_schedule_id: 0,
                overtime_enabled: false,
                overtime_multiplier: 1.5,
                directory_enabled: false,
                ..Default::default()
            },
        };
        if req.core_field_present("company_name") {
            input.company_name = req.company_name.clone();
        }
        if req.core_field_present("fiscal_year_start_month") {
            input.fiscal_year_start_month = req.fiscal_year_start_month;
        }
        if req.core_field_present("default_currency") {
            input.default_currency = req.default_currency.clone();
        }
        if req.core_field_present("default_timezone") {
            input.default_timezone = req.default_timezone.clone();
        }
        if req.core_field_present("default_work_schedule_id") {
            input.default_work_schedule_id = req.default_work_schedule_id;
        }
        if req.core_field_present("overtime_enabled") {
            input.overtime_enabled = req.overtime_enabled;
        }
        if req.core_field_present("overtime_multiplier") {
            input.overtime_multiplier = req.overtime_multiplier;
        }
        if req.core_field_present("work_week_start") {
            input.work_week_start = Some(req.work_week_start.clone());
        }
        if req.core_field_present("directory_enabled") {
            input.directory_enabled = req.directory_enabled;
        }
        match core.upsert_hr_config_resolved(business_id, input).await {
            Ok(config) => core_cfg = Some(config),
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to update HR config",
                )
            }
        }
    }
    let completed_at = req.setup_completed_at.and_then(|timestamp| {
        chrono::DateTime::from_timestamp(timestamp, 0).map(|value| value.naive_utc())
    });
    let cfg = match service.upsert_config_state(business_id, completed_at).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update HR config",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &UpsertHRConfigResponse {
            config: Some(to_config_payload(Some(&cfg), core_cfg.as_ref())),
        },
    )
}

#[cfg(test)]
mod week_start_tests {
    use super::*;

    #[test]
    fn week_start_accepts_both_spellings_and_preserves_omitted_values() {
        for body in [
            r#"{"workWeekStart":"Sunday"}"#,
            r#"{"work_week_start":"Sunday"}"#,
        ] {
            let patch = parse_upsert_payload(body.as_bytes()).unwrap();
            assert!(patch.has_core_config_fields);
            assert_eq!(patch.work_week_start, "Sunday");
        }
        let other = parse_upsert_payload(br#"{"directory_enabled":true}"#).unwrap();
        assert!(!other.core_field_present("work_week_start"));
        assert!(parse_upsert_payload(br#"{"work_week_start":"Friday"}"#).is_err());
    }
}
