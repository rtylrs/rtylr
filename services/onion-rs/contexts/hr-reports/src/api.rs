use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::post;
use axum::{Extension, Router};
use chrono::{NaiveDate, Utc};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use voxie_contracts::contracts::hr::report::v1::types::{
    GenerateReportRequest, GenerateReportResponse, ReportPayload, ReportRequestPayload,
};

use crate::application::ReportService;
use crate::domain::{
    ReportError, ReportParams, ReportRow, REPORT_TYPE_ATTENDANCE_SUMMARY, REPORT_TYPE_HEADCOUNT,
    REPORT_TYPE_LEAVE_SUMMARY, REPORT_TYPE_OVERTIME_SUMMARY, REPORT_TYPE_PAYROLL_SUMMARY,
    REPORT_TYPE_TIMESHEET_SUMMARY,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<ReportService>) -> Router {
    Router::new()
        .route("/hr/reports/generate", post(generate_report_legacy))
        .route(
            "/hr/report/v1/reports/generate",
            post(generate_report_contract),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request body"))
}

async fn ensure_report_access(
    service: &ReportService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    let business_id = service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())?;
    let dash_allowed = auth_user.has_any_app_scope(APP_HR)
        && (auth_user.has_app_permission(APP_HR, "hr:employees:manage")
            || auth_user.has_app_permission(APP_HR, "hr:payroll:view")
            || auth_user.has_app_permission(APP_HR, "hr:payroll:manage"));
    if !dash_allowed {
        let Some(core) = service.core() else {
            return Err(permission_denied());
        };
        let employee_id = core
            .get_employee_id_by_user_id(business_id, auth_user.user_id)
            .await
            .map_err(|_| permission_denied())?;
        let allowed = core
            .has_permission(business_id, employee_id, "view_reports")
            .await
            .unwrap_or(false);
        if !allowed {
            return Err(permission_denied());
        }
    }
    Ok(business_id)
}

#[derive(Debug, Default, Clone, Deserialize)]
struct ReportRequestData {
    #[serde(default)]
    report_type: String,
    #[serde(default)]
    date_from: String,
    #[serde(default)]
    date_to: String,
    #[serde(default)]
    location_id: Option<i64>,
    #[serde(default)]
    department_id: Option<i64>,
    #[serde(default)]
    employee_id: Option<i64>,
    #[serde(default)]
    format: String,
}

#[derive(Debug, Default, Deserialize)]
struct LegacyGenerateEnvelope {
    #[serde(default)]
    report_type: String,
    #[serde(default)]
    date_from: String,
    #[serde(default)]
    date_to: String,
    #[serde(default)]
    location_id: Option<i64>,
    #[serde(default)]
    department_id: Option<i64>,
    #[serde(default)]
    employee_id: Option<i64>,
    #[serde(default)]
    format: String,
    #[serde(default)]
    request: Option<Box<LegacyGenerateEnvelope>>,
}

impl LegacyGenerateEnvelope {
    fn into_data(&self) -> ReportRequestData {
        ReportRequestData {
            report_type: self.report_type.clone(),
            date_from: self.date_from.clone(),
            date_to: self.date_to.clone(),
            location_id: self.location_id,
            department_id: self.department_id,
            employee_id: self.employee_id,
            format: self.format.clone(),
        }
    }
}

fn validated_params(
    data: &ReportRequestData,
) -> Result<(String, String, String, NaiveDate, NaiveDate), Response> {
    let report_type = data.report_type.trim().to_string();
    if report_type.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "report_type is required",
        ));
    }
    let date_from_text = data.date_from.trim().to_string();
    if date_from_text.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "date_from is required",
        ));
    }
    let date_to_text = data.date_to.trim().to_string();
    if date_to_text.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "date_to is required",
        ));
    }
    let date_from = NaiveDate::parse_from_str(&date_from_text, "%Y-%m-%d").map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid date_from format, expected ISO-8601 date (YYYY-MM-DD)",
        )
    })?;
    let date_to = NaiveDate::parse_from_str(&date_to_text, "%Y-%m-%d").map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid date_to format, expected ISO-8601 date (YYYY-MM-DD)",
        )
    })?;
    if date_to < date_from {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "date_to must not be before date_from",
        ));
    }
    if (date_to - date_from).num_days() > 366 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "report date range must not exceed 366 days",
        ));
    }
    Ok((
        report_type,
        date_from_text,
        date_to_text,
        date_from,
        date_to,
    ))
}

fn report_columns_for(report_type: &str, rows: &[ReportRow]) -> Vec<String> {
    let known: Option<&[&str]> = match report_type {
        REPORT_TYPE_HEADCOUNT => Some(&[
            "department",
            "location",
            "employment_type",
            "status",
            "employee_count",
        ]),
        REPORT_TYPE_ATTENDANCE_SUMMARY => Some(&[
            "employee_id",
            "employee_name",
            "department",
            "total_records",
            "days_present",
            "days_late",
            "total_late_minutes",
            "total_duration_minutes",
        ]),
        REPORT_TYPE_LEAVE_SUMMARY => Some(&[
            "employee_id",
            "employee_name",
            "department",
            "leave_type",
            "entitled_days",
            "used_days",
            "pending_days",
            "remaining_days",
            "requests_in_period",
            "approved_days_in_period",
        ]),
        REPORT_TYPE_PAYROLL_SUMMARY => Some(&[
            "employee_id",
            "employee_name",
            "department",
            "total_base_pay",
            "total_overtime_pay",
            "total_bonuses",
            "total_deductions",
            "total_gross_pay",
            "total_net_pay",
            "total_hours_worked",
            "total_overtime_hours",
        ]),
        REPORT_TYPE_OVERTIME_SUMMARY => Some(&[
            "employee_id",
            "employee_name",
            "department",
            "total_requests",
            "approved_requests",
            "pending_requests",
            "rejected_requests",
            "approved_overtime_minutes",
            "avg_multiplier",
        ]),
        REPORT_TYPE_TIMESHEET_SUMMARY => Some(&[
            "employee_id",
            "employee_name",
            "department",
            "total_timesheets",
            "total_logged_minutes",
            "approved_minutes",
            "draft_minutes",
            "submitted_minutes",
        ]),
        _ => None,
    };
    if let Some(columns) = known {
        return columns.iter().map(|value| value.to_string()).collect();
    }
    if rows.is_empty() {
        return Vec::new();
    }
    let mut columns: Vec<String> = rows[0].keys().cloned().collect();
    columns.sort();
    columns
}

#[derive(Serialize)]
struct LegacyReportJsonResponse {
    report_type: String,
    generated_at: i64,
    columns: Vec<String>,
    rows: Vec<ReportRow>,
}

fn map_report_error(error: ReportError) -> Response {
    match error {
        ReportError::UnsupportedReportType => {
            onekit_error_response(StatusCode::UNPROCESSABLE_ENTITY, "Unsupported report type")
        }
        ReportError::GenerationFailed => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Report generation failed",
        ),
        ReportError::ReportTooLarge => onekit_error_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Report is too large; narrow the date range or filters",
        ),
    }
}

fn value_to_cell(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "<nil>".to_string(),
        Some(Value::String(value)) => value.clone(),
        Some(Value::Bool(value)) => value.to_string(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => {
            value.map(|value| value.to_string()).unwrap_or_default()
        }
    }
}

fn sanitize_csv_cell(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return value.to_string();
    }
    if matches!(bytes[0], b'=' | b'+' | b'-' | b'@' | b'\t' | b'\r') {
        return format!("'{value}");
    }
    value.to_string()
}

fn field_needs_quotes(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if value == "\\." {
        return true;
    }
    if value.chars().any(|character| {
        character == ',' || character == '"' || character == '\r' || character == '\n'
    }) {
        return true;
    }
    value
        .chars()
        .next()
        .map(|character| character.is_whitespace())
        .unwrap_or(false)
}

fn write_csv_record(out: &mut String, fields: &[String]) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        if field_needs_quotes(field) {
            out.push('"');
            for character in field.chars() {
                if character == '"' {
                    out.push('"');
                }
                out.push(character);
            }
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push('\n');
}

fn csv_bytes(rows: &[ReportRow]) -> Vec<u8> {
    if rows.is_empty() {
        return Vec::new();
    }
    let mut headers: Vec<String> = rows[0].keys().cloned().collect();
    headers.sort();
    let mut out = String::new();
    write_csv_record(&mut out, &headers);
    for row in rows {
        let fields: Vec<String> = headers
            .iter()
            .map(|header| sanitize_csv_cell(&value_to_cell(row.get(header))))
            .collect();
        write_csv_record(&mut out, &fields);
    }
    out.into_bytes()
}

fn csv_response(rows: &[ReportRow]) -> Response {
    let bytes = csv_bytes(rows);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv")
        .header(
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"report.csv\"",
        )
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

use axum::response::IntoResponse;

async fn generate_report_legacy(
    State(service): State<Arc<ReportService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let business_id = match ensure_report_access(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request body"),
    };
    let envelope: LegacyGenerateEnvelope = if bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
        LegacyGenerateEnvelope::default()
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request body")
            }
        }
    };
    let mut data = envelope.into_data();
    if let Some(inner) = envelope.request.as_deref() {
        if data.report_type.trim().is_empty() {
            data = inner.into_data();
        }
    }
    let (report_type, _from_text, _to_text, date_from, date_to) = match validated_params(&data) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let params = ReportParams {
        actor_id: auth_user.user_id,
        owner_id: auth_user.user_id,
        business_id,
        date_from: Some(date_from),
        date_to: Some(date_to),
        location_id: data.location_id,
        department_id: data.department_id,
        employee_id: data.employee_id,
        format: data.format.clone(),
    };
    let rows = match service
        .generate_report(business_id, &report_type, params)
        .await
    {
        Ok(rows) => rows,
        Err(error) => return map_report_error(error),
    };
    if data.format == "csv" {
        return csv_response(&rows);
    }
    let columns = report_columns_for(&report_type, &rows);
    json_response(
        StatusCode::OK,
        &LegacyReportJsonResponse {
            report_type,
            generated_at: Utc::now().timestamp(),
            columns,
            rows,
        },
    )
}

fn contract_request_to_data(req: &ReportRequestPayload) -> ReportRequestData {
    ReportRequestData {
        report_type: req.report_type.clone(),
        date_from: req.date_from.clone(),
        date_to: req.date_to.clone(),
        location_id: req.location_id,
        department_id: req.department_id,
        employee_id: req.employee_id,
        format: req.format.clone(),
    }
}

async fn generate_report_contract(
    State(service): State<Arc<ReportService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: GenerateReportRequest =
        if bytes.iter().all(|byte| byte.is_ascii_whitespace()) || bytes.as_slice() == b"null" {
            GenerateReportRequest::default()
        } else {
            match serde_json::from_slice(&bytes) {
                Ok(value) => value,
                Err(_) => {
                    return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
                }
            }
        };
    let Some(report_request) = body.request.as_deref() else {
        return validation_error_response(vec!["request is required".to_string()]);
    };
    let business_id = match ensure_report_access(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let data = contract_request_to_data(report_request);
    let (report_type, _from, _to, date_from, date_to) = match validated_params(&data) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let params = ReportParams {
        actor_id: auth_user.user_id,
        owner_id: auth_user.user_id,
        business_id,
        date_from: Some(date_from),
        date_to: Some(date_to),
        location_id: data.location_id,
        department_id: data.department_id,
        employee_id: data.employee_id,
        format: data.format.clone(),
    };
    let rows = match service
        .generate_report(business_id, &report_type, params)
        .await
    {
        Ok(rows) => rows,
        Err(error) => return map_report_error(error),
    };
    let generated_at = Utc::now().timestamp();
    let format = if data.format.is_empty() {
        "json".to_string()
    } else {
        data.format.clone()
    };
    let payload_bytes = if format == "csv" {
        csv_bytes(&rows)
    } else {
        let columns = report_columns_for(&report_type, &rows);
        serde_json::to_vec(&LegacyReportJsonResponse {
            report_type: report_type.clone(),
            generated_at,
            columns,
            rows,
        })
        .unwrap_or_default()
    };
    json_response(
        StatusCode::OK,
        &GenerateReportResponse {
            report: Some(Box::new(ReportPayload {
                report_type,
                generated_at,
                data: payload_bytes,
                format,
            })),
        },
    )
}

#[allow(dead_code)]
fn _map_type() -> Map<String, Value> {
    Map::new()
}
