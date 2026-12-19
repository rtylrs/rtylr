use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path, RawQuery, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, from_fn_with_state, Next};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use chrono::{NaiveDate, NaiveDateTime};
use onion_platform::http::{json_response, onekit_error_response};
use onion_platform::rate_limit::{enforce, RouteLimit};
use onion_platform::storage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::application::Service;
use crate::domain::*;

const MAX_JSON_BODY_BYTES: usize = 4 << 20;
const MAX_RESUME_UPLOAD_BYTES: i64 = 5 << 20;
const MAX_MULTIPART_BYTES: usize = (5 << 20) + (512 << 10);
const MAX_CV_ERROR_LENGTH: usize = 500;

const CODE_INVALID_FORM: &str = "invalid_form";
const CODE_UPLOAD_TOO_LARGE: &str = "upload_too_large";
const CODE_MISSING_FIELD: &str = "missing_field";
const CODE_CONSENT_REQUIRED: &str = "consent_required";
const CODE_INVALID_JOB_ID: &str = "invalid_job_id";
const CODE_INVALID_SALARY: &str = "invalid_salary";
const CODE_FIELD_TOO_LONG: &str = "field_too_long";
const CODE_CV_REQUIRED: &str = "cv_required";
const CODE_CV_TOO_LARGE: &str = "cv_too_large";
const CODE_CV_UNSUPPORTED_TYPE: &str = "cv_unsupported_type";
const CODE_SAVE_FAILED: &str = "application_save_failed";
const CODE_CV_UPLOAD_FAILED: &str = "cv_upload_failed";

#[derive(Clone)]
struct AdminAuth {
    admin_id: i64,
}

pub fn router(service: Arc<Service>) -> Router {
    let contact = Router::new()
        .route("/voxhire/contact", post(contact))
        .layer(from_fn_with_state(
            Arc::new(RouteLimit::new(10, Duration::from_secs(60))),
            enforce,
        ))
        .with_state(service.clone());
    let applications = Router::new()
        .route("/voxhire/applications", post(applications))
        .route("/voxhire/careers/apply", post(career_apply))
        .layer(from_fn_with_state(
            Arc::new(RouteLimit::new(5, Duration::from_secs(60))),
            enforce,
        ))
        .with_state(service.clone());
    let admin_login = Router::new()
        .route("/voxhire/admin/login", post(admin_login))
        .layer(from_fn_with_state(
            Arc::new(RouteLimit::new(10, Duration::from_secs(60))),
            enforce,
        ))
        .with_state(service.clone());

    let admin = Router::new()
        .route("/voxhire/admin/admins", get(list_admins).post(create_admin))
        .route("/voxhire/admin/me", get(admin_me))
        .route("/voxhire/admin/analytics", get(analytics))
        .route("/voxhire/admin/openings", get(list_openings))
        .route(
            "/voxhire/admin/openings/{id}/applications",
            get(list_applications),
        )
        .route("/voxhire/admin/careers", post(create_career))
        .route("/voxhire/admin/careers/{id}", put(update_career))
        .route("/voxhire/admin/careers/{id}/active", put(set_career_active))
        .route("/voxhire/admin/leads", get(list_leads))
        .route("/voxhire/admin/applications/{id}/cv", get(application_cv))
        .route(
            "/voxhire/admin/applications/{id}/timeline",
            get(application_timeline),
        )
        .route(
            "/voxhire/admin/applications/{id}/status",
            put(update_application_status),
        )
        .route(
            "/voxhire/admin/applications/{id}/review",
            put(update_application_review),
        )
        .route("/voxhire/admin/candidates", get(list_candidates))
        .route("/voxhire/admin/cv-jobs", get(list_cv_jobs))
        .route(
            "/voxhire/admin/cv-jobs/{source}/{id}/retry",
            put(retry_cv_job),
        )
        .route("/voxhire/admin/tasks", get(list_tasks).post(create_task))
        .route("/voxhire/admin/tasks/{id}", put(update_task))
        .route(
            "/voxhire/admin/shortlists",
            get(list_shortlists).post(create_shortlist),
        )
        .route(
            "/voxhire/admin/shortlists/{id}/items",
            post(add_shortlist_item),
        )
        .route_layer(middleware::from_fn_with_state(service.clone(), admin_auth))
        .with_state(service);

    Router::new()
        .merge(contact)
        .merge(applications)
        .merge(admin_login)
        .merge(admin)
}

async fn admin_auth(
    State(service): State<Arc<Service>>,
    mut request: Request,
    next: Next,
) -> Response {
    let header_value = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let token = header_value
        .strip_prefix("Bearer ")
        .unwrap_or(&header_value)
        .to_string();
    if token.is_empty() {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "Unauthorized");
    }
    match service.validate_admin_token(&token) {
        Ok(claims) => {
            request.extensions_mut().insert(AdminAuth {
                admin_id: claims.admin_id,
            });
            next.run(request).await
        }
        Err(_) => onekit_error_response(StatusCode::UNAUTHORIZED, "Unauthorized"),
    }
}

// ── common helpers ───────────────────────────────────────────────────

fn bad(message: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, message)
}

fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}

fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut values = HashMap::new();
    if let Some(query) = raw {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            values
                .entry(key.into_owned())
                .or_insert_with(|| value.into_owned());
        }
    }
    values
}

fn query_string(values: &HashMap<String, String>, name: &str) -> String {
    values.get(name).cloned().unwrap_or_default()
}

fn parse_i32_loose(raw: &str) -> i32 {
    if raw.is_empty() {
        return 0;
    }
    raw.parse::<i32>().unwrap_or(0)
}

async fn read_json<T: serde::de::DeserializeOwned + Default>(
    request: Request,
) -> Result<T, Response> {
    let (parts, body) = request.into_parts();
    let _ = parts;
    let bytes = axum::body::to_bytes(body, MAX_JSON_BODY_BYTES)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
        })?;
    parse_json(&bytes)
}

fn parse_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    let trimmed = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .map(|start| &bytes[start..])
        .unwrap_or(bytes);
    if trimmed == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

struct MultipartData {
    fields: HashMap<String, String>,
    files: HashMap<String, (String, String, Vec<u8>)>,
}

enum MultipartFailure {
    TooLarge,
    Malformed,
}

async fn read_multipart(request: Request) -> Result<MultipartData, MultipartFailure> {
    let content_type = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let boundary =
        multer::parse_boundary(&content_type).map_err(|_| MultipartFailure::Malformed)?;
    let (parts, body) = request.into_parts();
    let _ = parts;
    let bytes = axum::body::to_bytes(body, MAX_MULTIPART_BYTES)
        .await
        .map_err(|_| MultipartFailure::TooLarge)?;
    let stream = futures_util::stream::once(async move { Ok::<_, std::io::Error>(bytes) });
    let mut multipart = multer::Multipart::new(stream, boundary);
    let mut fields = HashMap::new();
    let mut files = HashMap::new();
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(_) => return Err(MultipartFailure::Malformed),
        };
        let name = field.name().unwrap_or("").to_string();
        let file_name = field.file_name().map(str::to_string);
        let content_type = field
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        let data = field
            .bytes()
            .await
            .map_err(|_| MultipartFailure::Malformed)?;
        if let Some(file_name) = file_name.filter(|name| !name.is_empty()) {
            files
                .entry(name)
                .or_insert((file_name, content_type, data.to_vec()));
        } else {
            fields
                .entry(name)
                .or_insert_with(|| String::from_utf8_lossy(&data).to_string());
        }
    }
    Ok(MultipartData { fields, files })
}

fn field_value(data: &MultipartData, name: &str) -> String {
    data.fields.get(name).cloned().unwrap_or_default()
}

fn admin_id_from(extension: &AdminAuth) -> i64 {
    extension.admin_id
}

fn parse_path_id(raw: &str, message: &str) -> Result<i64, Response> {
    match raw.parse::<i64>() {
        Ok(id) if id > 0 => Ok(id),
        _ => Err(bad(message)),
    }
}

fn validation_failed(fields: &[&str]) -> Response {
    bad(&format!(
        "Validation failed for fields: {}",
        fields.join(", ")
    ))
}

// ── apply responses ──────────────────────────────────────────────────

#[derive(Serialize)]
struct ApplyErrorBody<'a> {
    message: &'a str,
    code: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_length: Option<i64>,
}

fn apply_error(message: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, message)
}

fn apply_error_status(status: StatusCode, message: &str) -> Response {
    onekit_error_response(status, message)
}

fn apply_code_error(status: StatusCode, code: &str, message: &str) -> Response {
    json_response(
        status,
        &ApplyErrorBody {
            message,
            code,
            field: None,
            max_length: None,
        },
    )
}

fn apply_field_error(status: StatusCode, code: &str, field: &str, message: &str) -> Response {
    json_response(
        status,
        &ApplyErrorBody {
            message,
            code,
            field: Some(field),
            max_length: None,
        },
    )
}

fn apply_field_too_long(field: &str, max_length: i64) -> Response {
    let message = format!("{field} is too long");
    json_response(
        StatusCode::BAD_REQUEST,
        &ApplyErrorBody {
            message: &message,
            code: CODE_FIELD_TOO_LONG,
            field: Some(field),
            max_length: Some(max_length),
        },
    )
}

fn apply_success(id: i64, cv_upload_failed: bool) -> Response {
    let body = if cv_upload_failed {
        serde_json::json!({
            "id": id,
            "message": "Application received, but we could not store your CV. Our team will contact you to collect it.",
            "status": "success",
            "cv_stored": false,
            "warning_code": CODE_CV_UPLOAD_FAILED,
        })
    } else {
        serde_json::json!({
            "id": id,
            "message": "Application received",
            "status": "success",
            "cv_stored": true,
        })
    };
    json_response(StatusCode::OK, &body)
}

fn apply_duplicate(id: i64) -> Response {
    json_response(
        StatusCode::OK,
        &serde_json::json!({
            "id": id,
            "message": "Application received",
            "status": "success",
            "duplicate": true,
        }),
    )
}

fn resume_content_type(header_content_type: &str, filename: &str) -> String {
    let content_type = header_content_type.trim().to_lowercase();
    if !content_type.is_empty() && content_type != "application/octet-stream" {
        return content_type;
    }
    let lower = filename.to_lowercase();
    if lower.ends_with(".pdf") {
        return "application/pdf".into();
    }
    if lower.ends_with(".docx") {
        return "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into();
    }
    if lower.ends_with(".doc") {
        return "application/msword".into();
    }
    String::new()
}

fn allowed_voxhire_resume_content_type(content_type: &str) -> bool {
    matches!(
        content_type,
        "application/pdf"
            | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    )
}

async fn upload_cv(key: &str, content_type: &str, data: &[u8]) -> std::result::Result<(), String> {
    let client = storage::Storage::from_env_checked()?;
    let bytes = axum::body::Bytes::copy_from_slice(data);
    client
        .upload(key, content_type, bytes)
        .await
        .map_err(|error| error.to_string())
}

// ── contact ──────────────────────────────────────────────────────────

#[derive(Default)]
struct ContactRequest {
    company_name: String,
    your_name: String,
    your_title: String,
    work_email: String,
    phone: String,
    role: String,
    headcount: String,
    timeline: String,
    service: String,
    message: String,
    agency_opt_in: bool,
}

fn json_string_field(map: &serde_json::Map<String, Value>, names: &[&str]) -> Result<String, ()> {
    for name in names {
        if let Some(value) = map.get(*name) {
            return match value {
                Value::Null => Ok(String::new()),
                Value::String(text) => Ok(text.clone()),
                _ => Err(()),
            };
        }
    }
    Ok(String::new())
}

fn json_bool_field(map: &serde_json::Map<String, Value>, names: &[&str]) -> Result<bool, ()> {
    for name in names {
        if let Some(value) = map.get(*name) {
            return match value {
                Value::Null => Ok(false),
                Value::Bool(flag) => Ok(*flag),
                _ => Err(()),
            };
        }
    }
    Ok(false)
}

fn decode_contact(bytes: &[u8]) -> Result<ContactRequest, Response> {
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(ContactRequest::default());
    }
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))?;
    if value.is_null() {
        return Ok(ContactRequest::default());
    }
    let Some(map) = value.as_object() else {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid request",
        ));
    };
    let invalid = || onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request");
    Ok(ContactRequest {
        company_name: json_string_field(map, &["company_name", "companyName"])
            .map_err(|_| invalid())?,
        your_name: json_string_field(map, &["your_name", "yourName"]).map_err(|_| invalid())?,
        your_title: json_string_field(map, &["your_title", "yourTitle"]).map_err(|_| invalid())?,
        work_email: json_string_field(map, &["work_email", "workEmail"]).map_err(|_| invalid())?,
        phone: json_string_field(map, &["phone"]).map_err(|_| invalid())?,
        role: json_string_field(map, &["role"]).map_err(|_| invalid())?,
        headcount: json_string_field(map, &["headcount"]).map_err(|_| invalid())?,
        timeline: json_string_field(map, &["timeline"]).map_err(|_| invalid())?,
        service: json_string_field(map, &["service"]).map_err(|_| invalid())?,
        message: json_string_field(map, &["message"]).map_err(|_| invalid())?,
        agency_opt_in: json_bool_field(map, &["agency_opt_in", "agencyOptIn"])
            .map_err(|_| invalid())?,
    })
}

#[derive(Serialize)]
struct ContactResponse {
    id: i64,
    message: String,
    status: String,
}

async fn contact(State(service): State<Arc<Service>>, request: Request) -> Response {
    let (_, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_JSON_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
        }
    };
    let req = match decode_contact(&bytes) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.company_name.is_empty() {
        return apply_error("company_name is required");
    }
    if req.your_name.is_empty() {
        return apply_error("your_name is required");
    }
    if req.work_email.is_empty() {
        return apply_error("work_email is required");
    }
    if req.role.is_empty() {
        return apply_error("role is required");
    }
    match service
        .submit_company_lead(CompanyLeadInput {
            company_name: req.company_name,
            contact_name: req.your_name,
            contact_title: req.your_title,
            work_email: req.work_email,
            phone: req.phone,
            role: req.role,
            headcount: req.headcount,
            timeline: req.timeline,
            service: req.service,
            message: req.message,
            agency_opt_in: req.agency_opt_in,
        })
        .await
    {
        Ok(id) => json_response(
            StatusCode::OK,
            &ContactResponse {
                id,
                message: "Message received".into(),
                status: "success".into(),
            },
        ),
        Err(_) => failed("Failed to submit hiring inquiry"),
    }
}

// ── public apply endpoints ───────────────────────────────────────────

async fn applications(State(service): State<Arc<Service>>, request: Request) -> Response {
    let data = match read_multipart(request).await {
        Ok(data) => data,
        Err(MultipartFailure::TooLarge) => {
            return apply_code_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                CODE_UPLOAD_TOO_LARGE,
                "Upload is too large",
            )
        }
        Err(MultipartFailure::Malformed) => {
            return apply_code_error(
                StatusCode::BAD_REQUEST,
                CODE_INVALID_FORM,
                "Invalid multipart form",
            )
        }
    };
    let full_name = field_value(&data, "fullName").trim().to_string();
    let email = field_value(&data, "email").trim().to_string();
    if full_name.is_empty() {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_MISSING_FIELD,
            "fullName",
            "fullName is required",
        );
    }
    if email.is_empty() {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_MISSING_FIELD,
            "email",
            "email is required",
        );
    }
    let consent = field_value(&data, "consent")
        .trim()
        .eq_ignore_ascii_case("true");
    if !consent {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_CONSENT_REQUIRED,
            "consent",
            "consent is required",
        );
    }
    let input = TalentApplicationInput {
        full_name,
        email: email.clone(),
        phone: field_value(&data, "phone").trim().to_string(),
        country_of_residence: field_value(&data, "countryOfResidence").trim().to_string(),
        nationality: field_value(&data, "nationality").trim().to_string(),
        track: field_value(&data, "track").trim().to_string(),
        years_experience: field_value(&data, "yearsExperience").trim().to_string(),
        notice_period: field_value(&data, "noticePeriod").trim().to_string(),
        open_to: field_value(&data, "openTo").trim().to_string(),
        current_role: field_value(&data, "currentRole").trim().to_string(),
        desired_roles: field_value(&data, "desiredRoles").trim().to_string(),
        salary_expectation: field_value(&data, "salaryExpectation").trim().to_string(),
        work_authorization: field_value(&data, "workAuthorization").trim().to_string(),
        work_history: field_value(&data, "workHistory").trim().to_string(),
        education: field_value(&data, "education").trim().to_string(),
        linkedin_url: field_value(&data, "linkedinUrl").trim().to_string(),
        portfolio_url: field_value(&data, "portfolioUrl").trim().to_string(),
        pitch: field_value(&data, "pitch").trim().to_string(),
        consent,
        ..Default::default()
    };
    if let Some((field, max)) = talent_field_too_long(&input) {
        return apply_field_too_long(field, max);
    }
    let Some((file_name, content_type, bytes)) = data.files.get("cv") else {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_CV_REQUIRED,
            "cv",
            "CV is required",
        );
    };
    if bytes.len() as i64 > MAX_RESUME_UPLOAD_BYTES {
        return apply_field_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            CODE_CV_TOO_LARGE,
            "cv",
            "CV must be 5 MB or smaller",
        );
    }
    let content_type = resume_content_type(content_type, file_name);
    if !allowed_voxhire_resume_content_type(&content_type) {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_CV_UNSUPPORTED_TYPE,
            "cv",
            "Only PDF or DOCX CVs are accepted",
        );
    }
    match service.recent_talent_application(&email).await {
        Ok(id) if id > 0 => return apply_duplicate(id),
        _ => {}
    }
    let mut track_slug = slugify_track(&input.track);
    if track_slug.is_empty() {
        track_slug = "unspecified".into();
    }
    let key = format!(
        "voxhire/applications/{track_slug}/{}-{}",
        uuid::Uuid::new_v4(),
        cv_object_name(file_name)
    );
    let mut input = input;
    match upload_cv(&key, &content_type, bytes).await {
        Ok(()) => input.cv_key = key,
        Err(error) => {
            input.cv_upload_failed = true;
            input.cv_upload_error = truncate_runes(&error, MAX_CV_ERROR_LENGTH);
        }
    }
    match service.submit_talent_application(input.clone()).await {
        Ok(id) => apply_success(id, input.cv_upload_failed),
        Err(_) => apply_code_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            CODE_SAVE_FAILED,
            "We could not save your application. Our team has been alerted.",
        ),
    }
}

async fn career_apply(State(service): State<Arc<Service>>, request: Request) -> Response {
    let data = match read_multipart(request).await {
        Ok(data) => data,
        Err(MultipartFailure::TooLarge) => {
            return apply_code_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                CODE_UPLOAD_TOO_LARGE,
                "Upload is too large",
            )
        }
        Err(MultipartFailure::Malformed) => {
            return apply_code_error(
                StatusCode::BAD_REQUEST,
                CODE_INVALID_FORM,
                "Invalid multipart form",
            )
        }
    };
    let name = field_value(&data, "name").trim().to_string();
    let email = field_value(&data, "email").trim().to_string();
    if name.is_empty() {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_MISSING_FIELD,
            "name",
            "name is required",
        );
    }
    if email.is_empty() {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_MISSING_FIELD,
            "email",
            "email is required",
        );
    }
    let mut job_id = 0i64;
    let job_raw = field_value(&data, "job_id").trim().to_string();
    if !job_raw.is_empty() {
        if let Ok(value) = job_raw.parse::<i64>() {
            job_id = value;
        }
    }
    if job_id <= 0 {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_INVALID_JOB_ID,
            "job_id",
            "job_id is required",
        );
    }
    let salary = match parse_salary_expectation(&field_value(&data, "salary_expectation")) {
        Ok(value) => value,
        Err(()) => {
            return apply_field_error(
                StatusCode::BAD_REQUEST,
                CODE_INVALID_SALARY,
                "salary_expectation",
                "salary_expectation is out of range",
            )
        }
    };
    let input = CareerApplicationInput {
        job_id,
        name,
        email: email.clone(),
        phone: field_value(&data, "phone").trim().to_string(),
        location: field_value(&data, "location").trim().to_string(),
        salary_expectation: salary,
        work_history: field_value(&data, "work_history"),
        education: field_value(&data, "education"),
        experience_summary: field_value(&data, "experience_summary"),
        cover_letter: field_value(&data, "cover_letter"),
        ..Default::default()
    };
    if let Some((field, max)) = career_field_too_long(&input) {
        return apply_field_too_long(field, max);
    }
    let Some((file_name, content_type, bytes)) = data.files.get("cv") else {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_CV_REQUIRED,
            "cv",
            "CV is required",
        );
    };
    if bytes.len() as i64 > MAX_RESUME_UPLOAD_BYTES {
        return apply_field_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            CODE_CV_TOO_LARGE,
            "cv",
            "CV must be 5 MB or smaller",
        );
    }
    let content_type = resume_content_type(content_type, file_name);
    if !allowed_voxhire_resume_content_type(&content_type) {
        return apply_field_error(
            StatusCode::BAD_REQUEST,
            CODE_CV_UNSUPPORTED_TYPE,
            "cv",
            "Only PDF or DOCX CVs are accepted",
        );
    }
    match service.recent_career_application(job_id, &email).await {
        Ok(id) if id > 0 => return apply_duplicate(id),
        _ => {}
    }
    let key = format!(
        "voxire/applications/{job_id}/{}-{}",
        uuid::Uuid::new_v4(),
        cv_object_name(file_name)
    );
    let mut input = input;
    match upload_cv(&key, &content_type, bytes).await {
        Ok(()) => input.cv_key = key,
        Err(error) => {
            input.cv_upload_failed = true;
            input.cv_upload_error = truncate_runes(&error, MAX_CV_ERROR_LENGTH);
        }
    }
    match service.submit_career_application(input.clone()).await {
        Ok(id) => apply_success(id, input.cv_upload_failed),
        Err(_) => apply_code_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            CODE_SAVE_FAILED,
            "We could not save your application. Our team has been alerted.",
        ),
    }
}

// ── admin login / admins ─────────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
struct AdminLoginRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct AdminView {
    id: i64,
    email: String,
    name: String,
    created_at: String,
}

fn admin_view(admin: &Admin) -> AdminView {
    AdminView {
        id: admin.id,
        email: admin.email.clone(),
        name: admin.name.clone(),
        created_at: go_time_string(admin.created_at),
    }
}

#[derive(Serialize)]
struct AdminLoginResponse {
    token: String,
    admin: AdminView,
}

fn validate_email_password_tags(email: &str, password: &str) -> Option<Response> {
    let mut fields = Vec::new();
    if email.is_empty() {
        fields.push("Email (required)");
    }
    if password.is_empty() {
        fields.push("Password (required)");
    } else if password.chars().count() < 6 {
        fields.push("Password (min)");
    }
    if fields.is_empty() {
        None
    } else {
        Some(validation_failed(&fields))
    }
}

async fn admin_login(State(service): State<Arc<Service>>, request: Request) -> Response {
    let req: AdminLoginRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if let Some(response) = validate_email_password_tags(&req.email, &req.password) {
        return response;
    }
    if req.email.trim().is_empty() || req.password.len() < 6 {
        return apply_error("Email and a password of at least 6 characters are required");
    }
    match service.admin_login(&req.email, &req.password).await {
        Ok((token, admin)) => json_response(
            StatusCode::OK,
            &AdminLoginResponse {
                token,
                admin: admin_view(&admin),
            },
        ),
        Err(AppError::InvalidCredentials) => {
            apply_error_status(StatusCode::UNAUTHORIZED, "Invalid email or password")
        }
        Err(_) => failed("Login failed"),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateAdminRequest {
    email: String,
    password: String,
    name: String,
}

#[derive(Serialize)]
struct AdminResponse {
    admin: AdminView,
}

async fn create_admin(State(service): State<Arc<Service>>, request: Request) -> Response {
    let req: CreateAdminRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if let Some(response) = validate_email_password_tags(&req.email, &req.password) {
        return response;
    }
    if req.email.trim().is_empty() || req.password.len() < 6 {
        return apply_error("Email and a password of at least 6 characters are required");
    }
    match service
        .create_admin(&req.email, &req.password, &req.name)
        .await
    {
        Ok(admin) => json_response(
            StatusCode::OK,
            &AdminResponse {
                admin: admin_view(&admin),
            },
        ),
        Err(AppError::AdminExists) => apply_error_status(
            StatusCode::CONFLICT,
            "An admin with that email already exists",
        ),
        Err(AppError::InvalidInput(_)) => {
            apply_error("Email and a password of at least 6 characters are required")
        }
        Err(_) => failed("Failed to create admin"),
    }
}

async fn list_admins(State(service): State<Arc<Service>>) -> Response {
    match service.list_admins().await {
        Ok(admins) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "admins": admins.iter().map(admin_view).collect::<Vec<_>>(),
            }),
        ),
        Err(_) => failed("Failed to list admins"),
    }
}

async fn admin_me(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
) -> Response {
    match service.get_admin(admin_id_from(&auth)).await {
        Ok(admin) => json_response(
            StatusCode::OK,
            &serde_json::json!({ "admin": admin_view(&admin) }),
        ),
        Err(_) => apply_error_status(StatusCode::UNAUTHORIZED, "Unauthorized"),
    }
}

// ── admin openings / analytics ───────────────────────────────────────

#[derive(Serialize)]
struct OpeningView {
    id: i64,
    slug: String,
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    salary_min: f64,
    salary_max: f64,
    salary_currency: String,
    is_active: bool,
    new_count: i64,
    total_count: i64,
}

fn opening_view(opening: &Opening) -> OpeningView {
    OpeningView {
        id: opening.id,
        slug: opening.slug.clone(),
        title: opening.title.clone(),
        department: opening.department.clone(),
        location: opening.location.clone(),
        employment_type: opening.employment_type.clone(),
        work_mode: opening.work_mode.clone(),
        seniority: opening.seniority.clone(),
        details: opening.details.clone(),
        salary_min: opening.salary_min,
        salary_max: opening.salary_max,
        salary_currency: opening.salary_currency.clone(),
        is_active: opening.is_active,
        new_count: opening.new_count,
        total_count: opening.total_count,
    }
}

#[derive(Serialize)]
struct OpeningPageView {
    openings: Vec<OpeningView>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct AnalyticsView {
    totals: AnalyticsTotalsView,
    applications_by_status: Vec<AnalyticsBucketView>,
    cv_status_mix: Vec<AnalyticsBucketView>,
    task_status_mix: Vec<AnalyticsBucketView>,
    profile_functions: Vec<AnalyticsBucketView>,
    lead_service_mix: Vec<AnalyticsBucketView>,
    lead_timeline_mix: Vec<AnalyticsBucketView>,
    recent_days: Vec<AnalyticsDayView>,
    top_openings: Vec<AnalyticsOpeningView>,
    recent_activity: Vec<AnalyticsActivityView>,
}

#[derive(Serialize)]
struct AnalyticsTotalsView {
    open_jobs: i64,
    closed_jobs: i64,
    applications_total: i64,
    applications_7d: i64,
    applications_30d: i64,
    new_applications: i64,
    leads_total: i64,
    leads_7d: i64,
    leads_30d: i64,
    admins_total: i64,
    talent_pool_total: i64,
    talent_pool_7d: i64,
    talent_pool_30d: i64,
    cv_processed_total: i64,
    cv_pending_total: i64,
    cv_error_total: i64,
    cv_rate: f64,
    avg_salary_expectation: f64,
    open_tasks: i64,
    overdue_tasks: i64,
    shortlists_total: i64,
    shortlisted_candidates: i64,
}

#[derive(Serialize)]
struct AnalyticsBucketView {
    key: String,
    count: i64,
}

#[derive(Serialize)]
struct AnalyticsDayView {
    date: String,
    applications: i64,
    leads: i64,
}

#[derive(Serialize)]
struct AnalyticsOpeningView {
    id: i64,
    title: String,
    is_active: bool,
    total_count: i64,
    new_count: i64,
    recent_count: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_application_at: Option<String>,
}

#[derive(Serialize)]
struct AnalyticsActivityView {
    kind: String,
    id: i64,
    primary: String,
    secondary: String,
    meta: String,
    created_at: String,
}

fn analytics_view(analytics: &Analytics) -> AnalyticsView {
    let t = &analytics.totals;
    AnalyticsView {
        totals: AnalyticsTotalsView {
            open_jobs: t.open_jobs,
            closed_jobs: t.closed_jobs,
            applications_total: t.applications_total,
            applications_7d: t.applications_7d,
            applications_30d: t.applications_30d,
            new_applications: t.new_applications,
            leads_total: t.leads_total,
            leads_7d: t.leads_7d,
            leads_30d: t.leads_30d,
            admins_total: t.admins_total,
            talent_pool_total: t.talent_pool_total,
            talent_pool_7d: t.talent_pool_7d,
            talent_pool_30d: t.talent_pool_30d,
            cv_processed_total: t.cv_processed_total,
            cv_pending_total: t.cv_pending_total,
            cv_error_total: t.cv_error_total,
            cv_rate: t.cv_rate,
            avg_salary_expectation: t.avg_salary_expectation,
            open_tasks: t.open_tasks,
            overdue_tasks: t.overdue_tasks,
            shortlists_total: t.shortlists_total,
            shortlisted_candidates: t.shortlisted_candidates,
        },
        applications_by_status: analytics
            .applications_by_status
            .iter()
            .map(bucket_view)
            .collect(),
        cv_status_mix: analytics.cv_status_mix.iter().map(bucket_view).collect(),
        task_status_mix: analytics.task_status_mix.iter().map(bucket_view).collect(),
        profile_functions: analytics
            .profile_functions
            .iter()
            .map(bucket_view)
            .collect(),
        lead_service_mix: analytics.lead_service_mix.iter().map(bucket_view).collect(),
        lead_timeline_mix: analytics
            .lead_timeline_mix
            .iter()
            .map(bucket_view)
            .collect(),
        recent_days: analytics
            .recent_days
            .iter()
            .map(|day| AnalyticsDayView {
                date: day.date.clone(),
                applications: day.applications,
                leads: day.leads,
            })
            .collect(),
        top_openings: analytics
            .top_openings
            .iter()
            .map(|opening| AnalyticsOpeningView {
                id: opening.id,
                title: opening.title.clone(),
                is_active: opening.is_active,
                total_count: opening.total_count,
                new_count: opening.new_count,
                recent_count: opening.recent_count,
                last_application_at: opening.last_application_at.map(go_time_string),
            })
            .collect(),
        recent_activity: analytics
            .recent_activity
            .iter()
            .map(|activity| AnalyticsActivityView {
                kind: activity.kind.clone(),
                id: activity.id,
                primary: activity.primary.clone(),
                secondary: activity.secondary.clone(),
                meta: activity.meta.clone(),
                created_at: go_time_string(activity.created_at),
            })
            .collect(),
    }
}

fn bucket_view(bucket: &AnalyticsBucket) -> AnalyticsBucketView {
    AnalyticsBucketView {
        key: bucket.key.clone(),
        count: bucket.count,
    }
}

async fn analytics(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
) -> Response {
    match service.get_analytics(admin_id_from(&auth)).await {
        Ok(value) => json_response(
            StatusCode::OK,
            &serde_json::json!({ "analytics": analytics_view(&value) }),
        ),
        Err(_) => failed("Failed to load analytics"),
    }
}

async fn list_openings(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let values = parse_query(raw_query.as_deref());
    let limit = parse_i32_loose(&query_string(&values, "limit"));
    let offset = parse_i32_loose(&query_string(&values, "offset"));
    match service
        .list_openings_page_for_owner(admin_id_from(&auth), limit, offset)
        .await
    {
        Ok(page) => json_response(
            StatusCode::OK,
            &OpeningPageView {
                openings: page.openings.iter().map(opening_view).collect(),
                total: page.total,
                limit: page.limit,
                offset: page.offset,
            },
        ),
        Err(_) => failed("Failed to list openings"),
    }
}

// ── admin career mutations ───────────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
struct AdminCareerRequest {
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    salary_min: f64,
    salary_max: f64,
    salary_currency: String,
}

impl AdminCareerRequest {
    fn career_input(&self, id: i64) -> CareerInput {
        CareerInput {
            id,
            title: self.title.clone(),
            department: self.department.clone(),
            location: self.location.clone(),
            employment_type: self.employment_type.clone(),
            work_mode: self.work_mode.clone(),
            seniority: self.seniority.clone(),
            details: self.details.clone(),
            salary_min: self.salary_min,
            salary_max: self.salary_max,
            salary_currency: self.salary_currency.clone(),
        }
    }
}

#[derive(Serialize)]
struct CareerMutationResponse {
    career: OpeningView,
}

fn career_mutation_error(error: AppError, action: &str) -> Response {
    match error {
        AppError::InvalidInput(_) => apply_error("Title is required"),
        AppError::CareerNotFound => apply_error_status(StatusCode::NOT_FOUND, "Career not found"),
        _ => failed(&format!("Failed to {action} career")),
    }
}

async fn create_career(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    request: Request,
) -> Response {
    let req: AdminCareerRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.title.trim().is_empty() {
        return apply_error("Title is required");
    }
    match service
        .create_career(admin_id_from(&auth), req.career_input(0))
        .await
    {
        Ok(career) => json_response(
            StatusCode::OK,
            &CareerMutationResponse {
                career: opening_view(&career),
            },
        ),
        Err(error) => career_mutation_error(error, "create"),
    }
}

async fn update_career(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: AdminCareerRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    let id = match parse_path_id(&id, "Invalid career id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.title.trim().is_empty() {
        return apply_error("Title is required");
    }
    match service
        .update_career(admin_id_from(&auth), req.career_input(id))
        .await
    {
        Ok(career) => json_response(
            StatusCode::OK,
            &CareerMutationResponse {
                career: opening_view(&career),
            },
        ),
        Err(error) => career_mutation_error(error, "update"),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SetCareerActiveRequest {
    active: bool,
}

async fn set_career_active(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: SetCareerActiveRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    let id = match parse_path_id(&id, "Invalid career id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .set_career_active(admin_id_from(&auth), id, req.active)
        .await
    {
        Ok(career) => json_response(
            StatusCode::OK,
            &CareerMutationResponse {
                career: opening_view(&career),
            },
        ),
        Err(error) => career_mutation_error(error, "update active state for"),
    }
}

// ── admin leads / applications / candidates / cv jobs ────────────────

#[derive(Serialize)]
struct LeadView {
    id: i64,
    company_name: String,
    contact_name: String,
    contact_title: String,
    work_email: String,
    phone: String,
    role: String,
    headcount: String,
    timeline: String,
    service: String,
    message: String,
    agency_opt_in: bool,
    status: String,
    created_at: String,
}

async fn list_leads(State(service): State<Arc<Service>>) -> Response {
    match service.list_company_leads().await {
        Ok(leads) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "leads": leads.iter().map(|lead| LeadView {
                    id: lead.id,
                    company_name: lead.company_name.clone(),
                    contact_name: lead.contact_name.clone(),
                    contact_title: lead.contact_title.clone(),
                    work_email: lead.work_email.clone(),
                    phone: lead.phone.clone(),
                    role: lead.role.clone(),
                    headcount: lead.headcount.clone(),
                    timeline: lead.timeline.clone(),
                    service: lead.service.clone(),
                    message: lead.message.clone(),
                    agency_opt_in: lead.agency_opt_in,
                    status: lead.status.clone(),
                    created_at: go_time_string(lead.created_at),
                }).collect::<Vec<_>>()
            }),
        ),
        Err(_) => failed("Failed to list leads"),
    }
}

#[derive(Serialize, Default)]
struct CVProfileView {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skills: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    functions: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    industries: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    role_titles: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    seniority: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    years_experience: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    education: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    languages: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    certifications: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    locations: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    availability: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    salary_signals: Vec<String>,
}

fn profile_view(profile: &CVProfile) -> CVProfileView {
    CVProfileView {
        skills: profile.skills.clone(),
        functions: profile.functions.clone(),
        industries: profile.industries.clone(),
        role_titles: profile.role_titles.clone(),
        seniority: profile.seniority.clone(),
        years_experience: profile.years_experience.clone(),
        education: profile.education.clone(),
        languages: profile.languages.clone(),
        certifications: profile.certifications.clone(),
        locations: profile.locations.clone(),
        availability: profile.availability.clone(),
        salary_signals: profile.salary_signals.clone(),
    }
}

#[derive(Serialize, Default)]
struct MatchSignalView {
    score: i32,
    label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    summary: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    strengths: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    risks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    matched_terms: Vec<String>,
}

fn signal_view(signal: &MatchSignal) -> MatchSignalView {
    MatchSignalView {
        score: signal.score,
        label: signal.label.clone(),
        summary: signal.summary.clone(),
        strengths: signal.strengths.clone(),
        risks: signal.risks.clone(),
        matched_terms: signal.matched_terms.clone(),
    }
}

#[derive(Serialize)]
struct ApplicationView {
    id: i64,
    job_id: i64,
    name: String,
    email: String,
    phone: String,
    location: String,
    salary_expectation: f64,
    salary_currency: String,
    status: String,
    work_history: String,
    education: String,
    experience_summary: String,
    cover_letter: String,
    has_cv: bool,
    cv_processing_status: String,
    cv_processing_error: String,
    cv_summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_search_excerpt: String,
    cv_profile: CVProfileView,
    match_signal: MatchSignalView,
    #[serde(skip_serializing_if = "Option::is_none")]
    cv_processed_at: Option<String>,
    review_rating: i32,
    review_notes: String,
    next_step: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    reviewed_at: Option<String>,
    created_at: String,
}

fn application_view(app: &Application) -> ApplicationView {
    ApplicationView {
        id: app.id,
        job_id: app.job_id,
        name: app.name.clone(),
        email: app.email.clone(),
        phone: app.phone.clone(),
        location: app.location.clone(),
        salary_expectation: app.salary_expectation,
        salary_currency: app.salary_currency.clone(),
        status: app.status.clone(),
        work_history: app.work_history.clone(),
        education: app.education.clone(),
        experience_summary: app.experience_summary.clone(),
        cover_letter: app.cover_letter.clone(),
        has_cv: app.has_cv,
        cv_processing_status: app.cv_processing_status.clone(),
        cv_processing_error: app.cv_processing_error.clone(),
        cv_summary: app.cv_summary.clone(),
        cv_search_excerpt: app.cv_search_excerpt.clone(),
        cv_profile: profile_view(&app.cv_profile),
        match_signal: signal_view(&app.match_signal),
        cv_processed_at: app.cv_processed_at.map(go_time_string),
        review_rating: app.review_rating,
        review_notes: app.review_notes.clone(),
        next_step: app.next_step.clone(),
        reviewed_at: app.reviewed_at.map(go_time_string),
        created_at: go_time_string(app.created_at),
    }
}

async fn list_applications(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let job_id = match id.parse::<i64>() {
        Ok(id) if id > 0 => id,
        _ => return apply_error("Invalid opening id"),
    };
    let values = parse_query(raw_query.as_deref());
    let filter = ApplicationFilter {
        job_id,
        sort: query_string(&values, "sort").trim().to_string(),
        location: query_string(&values, "location").trim().to_string(),
        query: query_string(&values, "q").trim().to_string(),
        limit: parse_i32_loose(&query_string(&values, "limit")),
        offset: parse_i32_loose(&query_string(&values, "offset")),
    };
    let raw_limit = filter.limit;
    let raw_offset = filter.offset;
    match service
        .list_applications(admin_id_from(&auth), filter)
        .await
    {
        Ok((apps, total)) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "applications": apps.iter().map(application_view).collect::<Vec<_>>(),
                "total": total,
                "limit": raw_limit,
                "offset": raw_offset,
            }),
        ),
        Err(_) => failed("Failed to list applications"),
    }
}

async fn application_cv(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
) -> Response {
    let id = match id.parse::<i64>() {
        Ok(id) if id > 0 => id,
        _ => return apply_error("Invalid application id"),
    };
    match service
        .get_application_cv_url(admin_id_from(&auth), id)
        .await
    {
        Ok(url) => json_response(StatusCode::OK, &serde_json::json!({ "url": url })),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "No CV on file for this application")
        }
        Err(_) => failed("Failed to load CV"),
    }
}

#[derive(Serialize)]
struct TimelineEventView {
    kind: String,
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    detail: String,
    created_at: String,
}

async fn application_timeline(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
) -> Response {
    let id = match id.parse::<i64>() {
        Ok(id) if id > 0 => id,
        _ => return apply_error("Invalid application id"),
    };
    match service
        .list_application_timeline(admin_id_from(&auth), id)
        .await
    {
        Ok(events) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "events": events.iter().map(|event| TimelineEventView {
                    kind: event.kind.clone(),
                    title: event.title.clone(),
                    detail: event.detail.clone(),
                    created_at: go_time_string(event.created_at),
                }).collect::<Vec<_>>()
            }),
        ),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "Application not found")
        }
        Err(_) => failed("Failed to load timeline"),
    }
}

#[derive(Serialize)]
struct CandidateView {
    source: String,
    id: i64,
    #[serde(skip_serializing_if = "is_zero")]
    application_id: i64,
    #[serde(skip_serializing_if = "is_zero")]
    job_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    opening_title: String,
    name: String,
    email: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    phone: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    location: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    track: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    current_role: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    desired_roles: String,
    status: String,
    cv_processing_status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_processing_error: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_search_excerpt: String,
    cv_profile: CVProfileView,
    match_signal: MatchSignalView,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    cv_processed_at: Option<String>,
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

fn candidate_view(candidate: &Candidate) -> CandidateView {
    CandidateView {
        source: candidate.source.clone(),
        id: candidate.id,
        application_id: candidate.application_id,
        job_id: candidate.job_id,
        opening_title: candidate.opening_title.clone(),
        name: candidate.name.clone(),
        email: candidate.email.clone(),
        phone: candidate.phone.clone(),
        location: candidate.location.clone(),
        track: candidate.track.clone(),
        current_role: candidate.current_role.clone(),
        desired_roles: candidate.desired_roles.clone(),
        status: candidate.status.clone(),
        cv_processing_status: candidate.cv_processing_status.clone(),
        cv_processing_error: candidate.cv_processing_error.clone(),
        cv_summary: candidate.cv_summary.clone(),
        cv_search_excerpt: candidate.cv_search_excerpt.clone(),
        cv_profile: profile_view(&candidate.cv_profile),
        match_signal: signal_view(&candidate.match_signal),
        created_at: go_time_string(candidate.created_at),
        cv_processed_at: candidate.cv_processed_at.map(go_time_string),
    }
}

async fn list_candidates(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let values = parse_query(raw_query.as_deref());
    let filter = CandidateFilter {
        query: query_string(&values, "q").trim().to_string(),
        source: query_string(&values, "source").trim().to_string(),
        cv_status: query_string(&values, "cv_status").trim().to_string(),
        limit: parse_i32_loose(&query_string(&values, "limit")),
        offset: parse_i32_loose(&query_string(&values, "offset")),
    };
    let raw_limit = filter.limit;
    let raw_offset = filter.offset;
    match service.list_candidates(admin_id_from(&auth), filter).await {
        Ok((candidates, total)) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "candidates": candidates.iter().map(candidate_view).collect::<Vec<_>>(),
                "total": total,
                "limit": raw_limit,
                "offset": raw_offset,
            }),
        ),
        Err(_) => failed("Failed to list candidates"),
    }
}

#[derive(Serialize)]
struct CVJobView {
    source: String,
    id: i64,
    name: String,
    email: String,
    role: String,
    cv_key: String,
    cv_processing_status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_processing_error: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    cv_summary: String,
    cv_profile: CVProfileView,
    created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    cv_processed_at: Option<String>,
}

async fn list_cv_jobs(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let values = parse_query(raw_query.as_deref());
    let filter = CandidateFilter {
        query: query_string(&values, "q").trim().to_string(),
        source: query_string(&values, "source").trim().to_string(),
        cv_status: query_string(&values, "cv_status").trim().to_string(),
        limit: parse_i32_loose(&query_string(&values, "limit")),
        offset: 0,
    };
    match service.list_cv_jobs(admin_id_from(&auth), filter).await {
        Ok(jobs) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "jobs": jobs.iter().map(|job| CVJobView {
                    source: job.source.clone(),
                    id: job.id,
                    name: job.name.clone(),
                    email: job.email.clone(),
                    role: job.role.clone(),
                    cv_key: job.cv_key.clone(),
                    cv_processing_status: job.cv_processing_status.clone(),
                    cv_processing_error: job.cv_processing_error.clone(),
                    cv_summary: job.cv_summary.clone(),
                    cv_profile: profile_view(&job.cv_profile),
                    created_at: go_time_string(job.created_at),
                    cv_processed_at: job.cv_processed_at.map(go_time_string),
                }).collect::<Vec<_>>()
            }),
        ),
        Err(_) => failed("Failed to list CV jobs"),
    }
}

async fn retry_cv_job(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path((source, id)): Path<(String, String)>,
) -> Response {
    let id = match parse_path_id(&id, "Invalid CV job id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if source.trim() != "career" && source.trim() != "talent" {
        return apply_error("Invalid CV job");
    }
    match service
        .retry_cv_processing(admin_id_from(&auth), &source, id)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "status": "success" })),
        Err(AppError::InvalidInput(_)) => apply_error("Invalid CV job"),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "CV job not found")
        }
        Err(_) => failed("Failed to retry CV job"),
    }
}

// ── admin tasks ──────────────────────────────────────────────────────

#[derive(Serialize)]
struct TaskView {
    id: i64,
    application_id: i64,
    job_id: i64,
    opening_title: String,
    candidate_name: String,
    candidate_email: String,
    title: String,
    status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at: Option<String>,
    created_at: String,
}

fn task_view(task: &Task) -> TaskView {
    TaskView {
        id: task.id,
        application_id: task.application_id,
        job_id: task.job_id,
        opening_title: task.opening_title.clone(),
        candidate_name: task.candidate_name.clone(),
        candidate_email: task.candidate_email.clone(),
        title: task.title.clone(),
        status: task.status.clone(),
        due_at: task.due_at.map(go_time_string),
        completed_at: task.completed_at.map(go_time_string),
        created_at: go_time_string(task.created_at),
    }
}

#[derive(Serialize)]
struct TaskMutationResponse {
    task: TaskView,
}

async fn list_tasks(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let values = parse_query(raw_query.as_deref());
    match service
        .list_tasks(admin_id_from(&auth), &query_string(&values, "status"))
        .await
    {
        Ok(tasks) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "tasks": tasks.iter().map(task_view).collect::<Vec<_>>()
            }),
        ),
        Err(_) => failed("Failed to list tasks"),
    }
}

#[derive(Default)]
enum DueAtRaw {
    #[default]
    Missing,
    Null,
    Text(String),
    Invalid,
}

fn deserialize_due_at<'de, D>(deserializer: D) -> Result<DueAtRaw, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Null => DueAtRaw::Null,
        Value::String(text) => DueAtRaw::Text(text),
        _ => DueAtRaw::Invalid,
    })
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AdminTaskRequest {
    application_id: i64,
    title: String,
    status: String,
    #[serde(deserialize_with = "deserialize_due_at")]
    due_at: DueAtRaw,
}

fn parse_admin_time(raw: &str) -> Result<Option<NaiveDateTime>, ()> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Ok(Some(parsed.naive_local()));
    }
    if let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return Ok(Some(date.and_hms_opt(0, 0, 0).expect("midnight")));
    }
    Err(())
}

fn due_at_input(raw: &DueAtRaw) -> Result<(Option<NaiveDateTime>, bool), ()> {
    match raw {
        DueAtRaw::Missing => Ok((None, false)),
        DueAtRaw::Null => Ok((None, true)),
        DueAtRaw::Text(value) => Ok((parse_admin_time(value)?, true)),
        DueAtRaw::Invalid => Err(()),
    }
}

async fn create_task(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    request: Request,
) -> Response {
    let req: AdminTaskRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.application_id <= 0 || req.title.trim().is_empty() {
        return apply_error("Application and task title are required");
    }
    let (due_at, due_at_set) = match due_at_input(&req.due_at) {
        Ok(value) => value,
        Err(()) => return apply_error("Invalid due date"),
    };
    match service
        .upsert_task(
            admin_id_from(&auth),
            TaskInput {
                id: 0,
                application_id: req.application_id,
                title: req.title,
                status: req.status,
                due_at,
                due_at_set,
            },
        )
        .await
    {
        Ok(task) => json_response(
            StatusCode::OK,
            &TaskMutationResponse {
                task: task_view(&task),
            },
        ),
        Err(error) => task_mutation_error(error, "create"),
    }
}

fn task_mutation_error(error: AppError, action: &str) -> Response {
    match error {
        AppError::InvalidInput(_) => apply_error("Application and task title are required"),
        AppError::ApplicationNotFound => {
            apply_error_status(StatusCode::NOT_FOUND, "Task or application not found")
        }
        _ => failed(&format!("Failed to {action} task")),
    }
}

async fn update_task(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: AdminTaskRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    let id = match parse_path_id(&id, "Invalid task id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (due_at, due_at_set) = match due_at_input(&req.due_at) {
        Ok(value) => value,
        Err(()) => return apply_error("Invalid due date"),
    };
    match service
        .update_task(
            admin_id_from(&auth),
            TaskInput {
                id,
                application_id: req.application_id,
                title: req.title,
                status: req.status,
                due_at,
                due_at_set,
            },
        )
        .await
    {
        Ok(task) => json_response(
            StatusCode::OK,
            &TaskMutationResponse {
                task: task_view(&task),
            },
        ),
        Err(error) => task_mutation_error(error, "update"),
    }
}

// ── admin shortlists ─────────────────────────────────────────────────

#[derive(Serialize)]
struct ShortlistItemView {
    id: i64,
    shortlist_id: i64,
    application_id: i64,
    candidate_name: String,
    candidate_email: String,
    status: String,
    rank: i32,
    notes: String,
    cv_profile: CVProfileView,
    match_signal: MatchSignalView,
    created_at: String,
}

fn shortlist_item_view(item: &ShortlistItem) -> ShortlistItemView {
    ShortlistItemView {
        id: item.id,
        shortlist_id: item.shortlist_id,
        application_id: item.application_id,
        candidate_name: item.candidate_name.clone(),
        candidate_email: item.candidate_email.clone(),
        status: item.status.clone(),
        rank: item.rank,
        notes: item.notes.clone(),
        cv_profile: profile_view(&item.cv_profile),
        match_signal: signal_view(&item.match_signal),
        created_at: go_time_string(item.created_at),
    }
}

#[derive(Serialize)]
struct ShortlistView {
    id: i64,
    job_id: i64,
    job_title: String,
    name: String,
    status: String,
    notes: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<ShortlistItemView>,
    created_at: String,
    updated_at: String,
}

fn shortlist_view(shortlist: &Shortlist) -> ShortlistView {
    ShortlistView {
        id: shortlist.id,
        job_id: shortlist.job_id,
        job_title: shortlist.job_title.clone(),
        name: shortlist.name.clone(),
        status: shortlist.status.clone(),
        notes: shortlist.notes.clone(),
        items: shortlist.items.iter().map(shortlist_item_view).collect(),
        created_at: go_time_string(shortlist.created_at),
        updated_at: go_time_string(shortlist.updated_at),
    }
}

async fn list_shortlists(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let values = parse_query(raw_query.as_deref());
    let mut job_id = 0i64;
    let raw_job = query_string(&values, "job_id");
    if !raw_job.is_empty() {
        match raw_job.parse::<i64>() {
            Ok(value) if value > 0 => job_id = value,
            _ => return apply_error("Invalid job id"),
        }
    }
    match service.list_shortlists(admin_id_from(&auth), job_id).await {
        Ok(shortlists) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "shortlists": shortlists.iter().map(shortlist_view).collect::<Vec<_>>()
            }),
        ),
        Err(_) => failed("Failed to list shortlists"),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AdminShortlistRequest {
    job_id: i64,
    name: String,
    status: String,
    notes: String,
}

#[derive(Serialize)]
struct ShortlistMutationResponse {
    shortlist: ShortlistView,
}

async fn create_shortlist(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    request: Request,
) -> Response {
    let req: AdminShortlistRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.job_id <= 0 || req.name.trim().is_empty() {
        return apply_error("Job and shortlist name are required");
    }
    match service
        .create_shortlist(
            admin_id_from(&auth),
            ShortlistInput {
                job_id: req.job_id,
                name: req.name,
                status: req.status,
                notes: req.notes,
                ..Default::default()
            },
        )
        .await
    {
        Ok(shortlist) => json_response(
            StatusCode::OK,
            &ShortlistMutationResponse {
                shortlist: shortlist_view(&shortlist),
            },
        ),
        Err(AppError::InvalidInput(_)) => apply_error("Job and shortlist name are required"),
        Err(_) => failed("Failed to create shortlist"),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AddShortlistItemRequest {
    application_id: i64,
    rank: i32,
    notes: String,
}

#[derive(Serialize)]
struct ShortlistItemResponse {
    item: ShortlistItemView,
}

async fn add_shortlist_item(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: AddShortlistItemRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.application_id == 0 {
        return validation_failed(&["ApplicationID (required)"]);
    }
    if req.application_id < 0 {
        return validation_failed(&["ApplicationID (gt)"]);
    }
    let shortlist_id = match parse_path_id(&id, "Invalid shortlist id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .add_shortlist_item(
            admin_id_from(&auth),
            ShortlistItemInput {
                shortlist_id,
                application_id: req.application_id,
                rank: req.rank,
                notes: req.notes,
            },
        )
        .await
    {
        Ok(item) => json_response(
            StatusCode::OK,
            &ShortlistItemResponse {
                item: shortlist_item_view(&item),
            },
        ),
        Err(AppError::InvalidInput(_)) => apply_error("Shortlist and application are required"),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "Shortlist item not found")
        }
        Err(_) => failed("Failed to add shortlist item"),
    }
}

// ── admin application mutations ──────────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateApplicationStatusRequest {
    status: String,
}

async fn update_application_status(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: UpdateApplicationStatusRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.status.is_empty() {
        return validation_failed(&["Status (required)"]);
    }
    let id = match parse_path_id(&id, "Invalid application id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.status.trim().is_empty() {
        return apply_error("Status is required");
    }
    match service
        .update_application_status(admin_id_from(&auth), id, &req.status)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "status": "success" })),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "Application not found")
        }
        Err(AppError::InvalidInput(_)) => apply_error("Status is required"),
        Err(_) => failed("Failed to update status"),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateApplicationReviewRequest {
    status: String,
    review_rating: i32,
    review_notes: String,
    next_step: String,
}

async fn update_application_review(
    State(service): State<Arc<Service>>,
    Extension(auth): Extension<AdminAuth>,
    Path(id): Path<String>,
    request: Request,
) -> Response {
    let req: UpdateApplicationReviewRequest = match read_json(request).await {
        Ok(req) => req,
        Err(response) => return response,
    };
    if req.review_rating < 0 {
        return validation_failed(&["ReviewRating (min)"]);
    }
    if req.review_rating > 5 {
        return validation_failed(&["ReviewRating (max)"]);
    }
    let id = match parse_path_id(&id, "Invalid application id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .update_application_review(
            admin_id_from(&auth),
            id,
            ApplicationReviewInput {
                status: req.status,
                review_rating: req.review_rating,
                review_notes: req.review_notes,
                next_step: req.next_step,
            },
        )
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &serde_json::json!({ "status": "success" })),
        Err(AppError::ApplicationNotFound) => {
            apply_error_status(StatusCode::NOT_FOUND, "Application not found")
        }
        Err(AppError::InvalidInput(_)) => apply_error("Invalid review"),
        Err(_) => failed("Failed to update review"),
    }
}

#[allow(dead_code)]
fn _unused_bytes(_: Bytes, _: HeaderMap, _: Body) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn task_due(body: &str) -> std::result::Result<(Option<NaiveDateTime>, bool), ()> {
        let req: AdminTaskRequest = serde_json::from_str(body).expect("task json");
        due_at_input(&req.due_at)
    }

    #[test]
    fn task_due_at_tracks_presence_separately_from_value() {
        assert_eq!(task_due(r#"{"status":"done"}"#).unwrap(), (None, false));
        assert_eq!(
            task_due(r#"{"status":"done","due_at":""}"#).unwrap(),
            (None, true)
        );
        assert_eq!(
            task_due(r#"{"status":"done","due_at":null}"#).unwrap(),
            (None, true)
        );
        let date = NaiveDate::from_ymd_opt(2026, 10, 1)
            .and_then(|value| value.and_hms_opt(0, 0, 0))
            .expect("date");
        assert_eq!(
            task_due(r#"{"status":"done","due_at":"2026-10-01"}"#).unwrap(),
            (Some(date), true)
        );
        let rfc = NaiveDate::from_ymd_opt(2026, 10, 1)
            .and_then(|value| value.and_hms_opt(9, 30, 0))
            .expect("rfc");
        assert_eq!(
            task_due(r#"{"status":"done","due_at":"2026-10-01T09:30:00Z"}"#).unwrap(),
            (Some(rfc), true)
        );
        assert!(task_due(r#"{"status":"done","due_at":"not-a-date"}"#).is_err());
        assert!(task_due(r#"{"status":"done","due_at":42}"#).is_err());
    }

    #[test]
    fn admin_login_validation_tags_match_generated_validator() {
        assert!(validate_email_password_tags("", "").is_some());
        assert!(validate_email_password_tags("admin@example.com", "secret").is_none());
        assert!(validate_email_password_tags("admin@example.com", "12345").is_some());
    }
}
