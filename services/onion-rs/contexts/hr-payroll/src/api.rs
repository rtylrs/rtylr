use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch, post};
use axum::{Extension, Router};
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::hr::employees::payroll::runs::v1::types::{
    ApprovePayrollRunRequest, ApprovePayrollRunResponse, ExportPayrollRequest,
    ExportPayrollResponse, ListPayrollRunsResponse, PayrollEntryPayload, PayrollRunPayload,
    TriggerPayrollRunRequest, TriggerPayrollRunResponse,
};
use voxie_contracts::contracts::hr::payroll::v1::types::{
    ListPayrollResponse, MarkPayrollPaidRequest, MarkPayrollPaidResponse, PayrollRecord,
    RunPayrollRequest, RunPayrollResponse,
};

use crate::application::PayrollService;
use crate::domain::{
    cents_to_dollars, LegacyPayrollRecord, PayrollConfigRecord, PayrollEntryRecord, PayrollError,
    PayrollRunRecord,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<PayrollService>) -> Router {
    Router::new()
        .route(
            "/hr/payroll/config",
            get(get_payroll_config).put(upsert_payroll_config),
        )
        .route("/hr/payroll/runs", get(list_payroll_runs))
        .route("/hr/payroll/runs/trigger", post(trigger_payroll_run))
        .route("/hr/payroll/runs/{id}", get(get_payroll_run))
        .route("/hr/payroll/runs/{id}/approve", post(approve_payroll_run))
        .route("/hr/payroll/runs/{id}/export", post(export_payroll_run))
        .route("/hr/payroll/my-runs", get(list_my_payroll_runs))
        .route("/hr/payroll/my-runs/{id}", get(get_my_payroll_run))
        .route(
            "/hr/employees/payroll/runs/v1/runs",
            get(list_contract_payroll_runs),
        )
        .route(
            "/hr/employees/payroll/runs/v1/runs/trigger",
            post(contract_trigger_payroll_run),
        )
        .route(
            "/hr/employees/payroll/runs/v1/runs/{id}/approve",
            patch(contract_approve_payroll_run),
        )
        .route(
            "/hr/employees/payroll/runs/v1/runs/export",
            post(contract_export_payroll),
        )
        .route("/hr/payroll/v1/payroll", get(list_payroll_records))
        .route("/hr/payroll/v1/payroll/run", post(run_payroll))
        .route(
            "/hr/payroll/v1/payroll/{id}/mark-paid",
            post(mark_payroll_paid),
        )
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

fn decode_optional_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    legacy: bool,
) -> Result<Option<T>, Response> {
    if is_empty_json(bytes) {
        return Ok(None);
    }
    serde_json::from_slice::<Option<T>>(bytes).map_err(|_| {
        if legacy {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request")
        } else {
            onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
        }
    })
}

fn parse_legacy_path_id(raw: &str, message: &str) -> Result<i64, Response> {
    raw.parse::<i64>()
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, message))
}

fn parse_contract_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

fn parse_legacy_query_i32(raw_query: Option<&str>, key: &str) -> Result<i32, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(0),
        Some(value) => value.parse::<i32>().map_err(|error| {
            let text = error.to_string();
            let reason = if text.contains("too large")
                || text.contains("too small")
                || text.contains("out of range")
            {
                "value out of range"
            } else {
                "invalid syntax"
            };
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!(
                    "invalid query parameter \"{key}\": strconv.ParseInt: parsing \"{value}\": {reason}"
                ),
            )
        }),
    }
}

async fn resolve_business(service: &PayrollService, auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn require_payroll_permission(auth_user: &AuthUser, permission: &str) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || !auth_user.has_app_permission(APP_HR, permission)
        || !auth_user.has_any_app_scope(APP_HR)
    {
        return Err(permission_denied());
    }
    Ok(())
}

fn has_dash_payroll_manage(auth_user: &AuthUser) -> bool {
    auth_user.has_any_app_scope(APP_HR) && auth_user.has_app_permission(APP_HR, "hr:payroll:manage")
}

fn unix_time_or_go_zero(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or(-62_135_596_800)
}

fn format_date_go(value: Option<NaiveDate>) -> String {
    value
        .map(|date| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn format_time_go(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn run_payload(run: &PayrollRunRecord, entries: &[PayrollEntryRecord]) -> PayrollRunPayload {
    PayrollRunPayload {
        id: run.id,
        owner_id: run.owner_id,
        period_start: run.period_start.clone(),
        period_end: run.period_end.clone(),
        status: run.status.clone(),
        created_by: run.created_by,
        approved_by: if run.approved_by != 0 {
            Some(run.approved_by)
        } else {
            None
        },
        exported_at: run.exported_at.map(|time| time.and_utc().timestamp()),
        total_gross: cents_to_dollars(run.total_gross_cents),
        total_net: cents_to_dollars(run.total_net_cents),
        entries: entries.iter().map(entry_payload).collect(),
        created_at: unix_time_or_go_zero(run.created_at),
        updated_at: unix_time_or_go_zero(run.updated_at),
    }
}

fn entry_payload(entry: &PayrollEntryRecord) -> PayrollEntryPayload {
    PayrollEntryPayload {
        id: entry.id,
        owner_id: entry.owner_id,
        payroll_run_id: entry.payroll_run_id,
        employee_id: entry.employee_id,
        base_pay: cents_to_dollars(entry.base_pay_cents),
        overtime_pay: cents_to_dollars(entry.overtime_pay_cents),
        deductions: cents_to_dollars(entry.deductions_cents),
        bonuses: cents_to_dollars(entry.bonuses_cents),
        net_pay: cents_to_dollars(entry.net_pay_cents),
        hours_worked: entry.hours_worked,
        overtime_hours: entry.overtime_hours,
        created_at: unix_time_or_go_zero(entry.created_at),
        updated_at: unix_time_or_go_zero(entry.updated_at),
    }
}

async fn load_run_payload_with_entries(
    service: &PayrollService,
    business_id: i64,
    run: PayrollRunRecord,
) -> Result<PayrollRunPayload, PayrollError> {
    let entries = service.list_payroll_entries(business_id, run.id).await?;
    Ok(run_payload(&run, &entries))
}

#[derive(Serialize)]
struct LegacyPayrollConfigResponse {
    id: i64,
    owner_id: i64,
    period_type: String,
    pay_day_of_month: i32,
    overtime_enabled: bool,
    created_at: i64,
    updated_at: i64,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyUpsertPayrollConfigRequest {
    #[serde(default)]
    period_type: String,
    #[serde(default)]
    pay_day_of_month: i32,
    #[serde(default)]
    overtime_enabled: bool,
}

#[derive(Serialize)]
struct LegacySuccessResponse {
    success: bool,
}

#[derive(Serialize)]
struct LegacyListPayrollRunsResponse {
    runs: Vec<PayrollRunPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct LegacyPayrollRunResponse {
    run: PayrollRunPayload,
    #[serde(skip_serializing_if = "Option::is_none")]
    entries: Option<Vec<PayrollEntryPayload>>,
}

#[derive(Serialize)]
struct LegacyTriggerPayrollRunResponse {
    run: PayrollRunPayload,
    entries: Vec<PayrollEntryPayload>,
}

#[derive(Serialize)]
struct LegacyMyPayrollRunResponse {
    run: PayrollRunPayload,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyTriggerRequest {
    #[serde(default)]
    period_start: String,
    #[serde(default)]
    period_end: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyApproveRequest {
    #[serde(default)]
    #[allow(dead_code)]
    run_id: i64,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyExportRequest {
    #[serde(default)]
    #[allow(dead_code)]
    run_id: i64,
}

async fn get_payroll_config(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.get_payroll_config(business_id).await {
        Ok(config) => json_response(
            StatusCode::OK,
            &LegacyPayrollConfigResponse {
                id: config.id,
                owner_id: config.owner_id,
                period_type: config.period_type,
                pay_day_of_month: config.pay_day_of_month,
                overtime_enabled: config.overtime_enabled,
                created_at: unix_time_or_go_zero(config.created_at),
                updated_at: unix_time_or_go_zero(config.updated_at),
            },
        ),
        Err(PayrollError::PayrollNotConfigured) => onekit_error_response(
            StatusCode::NOT_FOUND,
            "Payroll not configured for this company",
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get payroll config",
        ),
    }
}

async fn upsert_payroll_config(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, true).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyUpsertPayrollConfigRequest = match decode_body(&bytes, true) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !req.period_type.is_empty()
        && req.period_type != "weekly"
        && req.period_type != "biweekly"
        && req.period_type != "monthly"
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_type must be weekly, biweekly, or monthly",
        );
    }
    if req.period_type == "monthly"
        && req.pay_day_of_month != 0
        && (req.pay_day_of_month < 1 || req.pay_day_of_month > 28)
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "pay_day_of_month must be between 1 and 28",
        );
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let config = PayrollConfigRecord {
        period_type: req.period_type,
        pay_day_of_month: req.pay_day_of_month,
        overtime_enabled: req.overtime_enabled,
        ..Default::default()
    };
    match service.upsert_payroll_config(business_id, config).await {
        Ok(()) => json_response(StatusCode::OK, &LegacySuccessResponse { success: true }),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update payroll config",
        ),
    }
}

async fn list_payroll_runs(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut limit = match parse_legacy_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut offset = match parse_legacy_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if limit <= 0 {
        limit = 50;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    let (runs, total) = match service.list_payroll_runs(business_id, limit, offset).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list payroll runs",
            )
        }
    };
    let mut payloads = Vec::with_capacity(runs.len());
    for run in runs {
        let payload = match load_run_payload_with_entries(&service, business_id, run).await {
            Ok(payload) => payload,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list payroll runs",
                )
            }
        };
        payloads.push(payload);
    }
    json_response(
        StatusCode::OK,
        &LegacyListPayrollRunsResponse {
            runs: payloads,
            total,
            limit,
            offset,
        },
    )
}

async fn get_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid payroll run id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.get_payroll_run(business_id, id).await {
        Ok((run, entries)) => {
            let entry_payloads: Vec<PayrollEntryPayload> =
                entries.iter().map(entry_payload).collect();
            let mut payload = run_payload(&run, &entries);
            payload.entries = entry_payloads.clone();
            json_response(
                StatusCode::OK,
                &LegacyPayrollRunResponse {
                    run: payload,
                    entries: Some(entry_payloads),
                },
            )
        }
        Err(PayrollError::PayrollRunNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Payroll run not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get payroll run",
        ),
    }
}

async fn list_my_payroll_runs(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut limit = match parse_legacy_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_legacy_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match service
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return permission_denied(),
    };
    if limit <= 0 {
        limit = 50;
    }
    if limit > 100 {
        limit = 100;
    }
    let (runs, total) = match service
        .list_my_payroll_runs(business_id, employee_id, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list payroll runs",
            )
        }
    };
    let payloads = runs.iter().map(|run| run_payload(run, &[])).collect();
    json_response(
        StatusCode::OK,
        &LegacyListPayrollRunsResponse {
            runs: payloads,
            total,
            limit,
            offset,
        },
    )
}

async fn get_my_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    if auth_user.user_id <= 0 {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid payroll run id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match service
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    {
        Ok(id) if id > 0 => id,
        _ => return permission_denied(),
    };
    match service
        .get_my_payroll_run(business_id, id, employee_id)
        .await
    {
        Ok((run, entry)) => {
            let entries = vec![entry];
            let payload = run_payload(&run, &entries);
            json_response(StatusCode::OK, &LegacyMyPayrollRunResponse { run: payload })
        }
        Err(PayrollError::PayrollRunNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Payroll run not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get payroll run",
        ),
    }
}

fn map_trigger_error(error: PayrollError) -> Response {
    match error {
        PayrollError::PayrollRunAlreadyExists => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll run already exists for this period",
        ),
        PayrollError::PayrollNotConfigured => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Payroll not configured for this company",
        ),
        PayrollError::OvertimeConfigMissing => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Overtime is enabled but overtime rates are not configured",
        ),
        PayrollError::OvertimeRateMissing => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Approved overtime requires an hourly rate for every employee",
        ),
        PayrollError::InvalidDateRange => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid date range")
        }
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to trigger payroll run",
        ),
    }
}

async fn trigger_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, true).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: LegacyTriggerRequest = match decode_body(&bytes, true) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.period_start.is_empty() || req.period_end.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_start and period_end are required",
        );
    }
    if NaiveDate::parse_from_str(&req.period_start, "%Y-%m-%d").is_err() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_start must be in YYYY-MM-DD format",
        );
    }
    if NaiveDate::parse_from_str(&req.period_end, "%Y-%m-%d").is_err() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_end must be in YYYY-MM-DD format",
        );
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:execute") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .trigger_payroll_run(
            business_id,
            auth_user.user_id,
            &req.period_start,
            &req.period_end,
        )
        .await
    {
        Ok((run, entries)) => {
            let entry_payloads: Vec<PayrollEntryPayload> =
                entries.iter().map(entry_payload).collect();
            let mut payload = run_payload(&run, &entries);
            payload.entries = entry_payloads.clone();
            json_response(
                StatusCode::OK,
                &LegacyTriggerPayrollRunResponse {
                    run: payload,
                    entries: entry_payloads,
                },
            )
        }
        Err(error) => map_trigger_error(error),
    }
}

fn map_approve_error(error: PayrollError) -> Response {
    match error {
        PayrollError::PayrollRunNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Payroll run not found")
        }
        PayrollError::ApprovalChainNotConfigured => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Approval chain not configured for payroll",
        ),
        PayrollError::PayrollApprovalChainInvalid => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Payroll approval requires exactly one configured approval level",
        ),
        PayrollError::PayrollEmployeeInactive => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll contains an inactive or missing employee",
        ),
        PayrollError::PayrollRunNotApprovable => {
            onekit_error_response(StatusCode::CONFLICT, "Payroll run is no longer approvable")
        }
        PayrollError::PayrollSelfApproval | PayrollError::PayrollApproverNotAllowed => {
            onekit_error_response(StatusCode::FORBIDDEN, &error.to_string())
        }
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to approve payroll run",
        ),
    }
}

async fn approve_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, true).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    if let Err(response) = decode_body::<LegacyApproveRequest>(&bytes, true) {
        return response;
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid payroll run id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .approve_payroll_run(
            business_id,
            id,
            auth_user.user_id,
            has_dash_payroll_manage(&auth_user),
        )
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &LegacySuccessResponse { success: true }),
        Err(error) => map_approve_error(error),
    }
}

fn map_export_error(error: PayrollError) -> Response {
    match error {
        PayrollError::PayrollRunNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Payroll run not found")
        }
        PayrollError::PayrollRunNotApproved => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Payroll run must be approved before export",
        ),
        PayrollError::PayrollAlreadyExported => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll run has already been exported",
        ),
        PayrollError::PayrollExportInProgress => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll run export is already in progress",
        ),
        PayrollError::PayrollEmployeeInactive => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll contains an inactive or missing employee",
        ),
        PayrollError::FinanceIntegrationUnavailable => onekit_error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Finance integration is unavailable",
        ),
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to export payroll",
        ),
    }
}

async fn export_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, true).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    if let Err(response) = decode_body::<LegacyExportRequest>(&bytes, true) {
        return response;
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_legacy_path_id(&raw_id, "Invalid payroll run id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.export_payroll_to_finance(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &LegacySuccessResponse { success: true }),
        Err(error) => map_export_error(error),
    }
}

async fn list_contract_payroll_runs(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:view") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let limit = 50;
    let offset = 0;
    let (runs, total) = match service.list_payroll_runs(business_id, limit, offset).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list payroll runs",
            )
        }
    };
    let mut payloads = Vec::with_capacity(runs.len());
    for run in runs {
        match load_run_payload_with_entries(&service, business_id, run).await {
            Ok(payload) => payloads.push(payload),
            Err(_) => {
                return onekit_error_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Failed to list payroll runs",
                )
            }
        }
    }
    json_response(
        StatusCode::OK,
        &ListPayrollRunsResponse {
            runs: payloads,
            total,
            limit,
            offset,
        },
    )
}

async fn contract_trigger_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: TriggerPayrollRunRequest = match decode_body(&bytes, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.period_start.is_empty() {
        violations.push("period_start is required".to_string());
    }
    if req.period_end.is_empty() {
        violations.push("period_end is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:execute") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .trigger_payroll_run(
            business_id,
            auth_user.user_id,
            &req.period_start,
            &req.period_end,
        )
        .await
    {
        Ok((run, entries)) => {
            let payload = run_payload(&run, &entries);
            json_response(
                StatusCode::OK,
                &TriggerPayrollRunResponse {
                    run: Some(Box::new(payload)),
                },
            )
        }
        Err(error) => map_trigger_error(error),
    }
}

async fn contract_approve_payroll_run(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    if let Err(response) = decode_optional_body::<ApprovePayrollRunRequest>(&bytes, false) {
        return response;
    }
    let id = match parse_contract_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .approve_payroll_run(
            business_id,
            id,
            auth_user.user_id,
            has_dash_payroll_manage(&auth_user),
        )
        .await
    {
        Ok(()) => match service.get_payroll_run(business_id, id).await {
            Ok((run, entries)) => json_response(
                StatusCode::OK,
                &ApprovePayrollRunResponse {
                    run: Some(Box::new(run_payload(&run, &entries))),
                },
            ),
            Err(_) => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to approve payroll run",
            ),
        },
        Err(error) => map_approve_error(error),
    }
}

async fn contract_export_payroll(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ExportPayrollRequest = match decode_body(&bytes, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.run_id {
        None => violations.push("run_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("run_id must be greater than 0".to_string()),
        _ => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_payroll_permission(&auth_user, "hr:payroll:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let run_id = req.run_id.unwrap_or(0);
    match service.export_payroll_to_finance(business_id, run_id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &ExportPayrollResponse {
                batch_id: format!("payroll-run-{run_id}"),
            },
        ),
        Err(error) => map_export_error(error),
    }
}

async fn resolve_identity(
    service: &PayrollService,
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

async fn can_view_compensation(
    service: &PayrollService,
    auth_user: &AuthUser,
    business_id: i64,
) -> bool {
    if auth_user.user_id <= 0 {
        return false;
    }
    if auth_user.has_any_app_scope(APP_HR)
        && (auth_user.has_app_permission(APP_HR, "hr:payroll:view")
            || auth_user.has_app_permission(APP_HR, "hr:payroll:manage")
            || auth_user.has_app_permission(APP_HR, "hr:employees:sensitive_view"))
    {
        return true;
    }
    let Some(core) = service.core() else {
        return false;
    };
    let Ok(employee_id) = core
        .get_employee_id_by_user_id(business_id, auth_user.user_id)
        .await
    else {
        return false;
    };
    if employee_id <= 0 {
        return false;
    }
    for key in ["manage_employees", "manage_payroll"] {
        match core.has_permission(business_id, employee_id, key).await {
            Ok(true) => return true,
            Ok(false) => {}
            Err(_) => return false,
        }
    }
    false
}

fn legacy_payroll_record(
    record: &LegacyPayrollRecord,
    compensation_visible: bool,
) -> PayrollRecord {
    PayrollRecord {
        id: record.id,
        owner_id: record.owner_id,
        staff_id: record.staff_id,
        period_start: format_date_go(record.period_start),
        period_end: format_date_go(record.period_end),
        period_label: record.period_label.clone(),
        regular_hours: record.regular_hours,
        overtime_hours: record.overtime_hours,
        base_pay: if compensation_visible {
            record.base_pay
        } else {
            0.0
        },
        overtime_pay: if compensation_visible {
            record.overtime_pay
        } else {
            0.0
        },
        bonuses: if compensation_visible {
            record.bonuses
        } else {
            0.0
        },
        deductions: if compensation_visible {
            record.deductions
        } else {
            0.0
        },
        tax_withheld: if compensation_visible {
            record.tax_withheld
        } else {
            0.0
        },
        net_pay: if compensation_visible {
            record.net_pay
        } else {
            0.0
        },
        status: record.status.clone(),
        paid_at: format_time_go(record.paid_at),
        notes: record.notes.clone(),
        created_at: format_time_go(record.created_at),
    }
}

async fn list_payroll_records(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let period_label = first_query_value(raw_query.as_deref(), "period_label").unwrap_or_default();
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let records = match service
        .list_payroll_records(business_id, &period_label)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list payroll records",
            )
        }
    };
    let visible = can_view_compensation(&service, &auth_user, business_id).await;
    let payloads = records
        .iter()
        .map(|record| legacy_payroll_record(record, visible))
        .collect();
    json_response(StatusCode::OK, &ListPayrollResponse { records: payloads })
}

async fn run_payroll(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: RunPayrollRequest = match decode_body(&bytes, false) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.period_start.is_empty() {
        violations.push("period_start is required".to_string());
    }
    if req.period_end.is_empty() {
        violations.push("period_end is required".to_string());
    }
    if req.period_label.is_empty() {
        violations.push("period_label is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service
        .run_payroll(
            business_id,
            &req.period_start,
            &req.period_end,
            &req.period_label,
        )
        .await
    {
        Ok(count) => json_response(
            StatusCode::OK,
            &RunPayrollResponse {
                records_created: count,
            },
        ),
        Err(PayrollError::PeriodAlreadyPaid) => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll for this period has already been paid and cannot be recalculated",
        ),
        Err(PayrollError::PeriodConflict) => onekit_error_response(
            StatusCode::CONFLICT,
            "Payroll for this period changed while it was being written. Retry the run.",
        ),
        Err(error) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to run payroll: {error}"),
        ),
    }
}

async fn mark_payroll_paid(
    State(service): State<Arc<PayrollService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request, false).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    if let Err(response) = decode_optional_body::<MarkPayrollPaidRequest>(&bytes, false) {
        return response;
    }
    let id = match parse_contract_path_id(&raw_id) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let (business_id, _) = match resolve_identity(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.mark_payroll_paid(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &MarkPayrollPaidResponse { success: true }),
        Err(PayrollError::RecordHasPaidSibling) => onekit_error_response(
            StatusCode::CONFLICT,
            "This employee already has a paid record for this period",
        ),
        Err(PayrollError::RecordAlreadyPaid) | Err(PayrollError::RecordNotFound) => {
            onekit_error_response(
                StatusCode::CONFLICT,
                "Payroll record not found or already paid",
            )
        }
        Err(error) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to mark payroll as paid: {error}"),
        ),
    }
}
