use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{RawQuery, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_RECRUIT;
use onion_platform::http::{json_response, onekit_error_response};
use onion_platform::rate_limit::{enforce, RouteLimit};
use onion_platform::storage;
use serde::{Deserialize, Serialize};
use voxie_contracts::contracts::recruit::career::v1::types::{
    ListSubmissionsRequest as ContractListSubmissionsRequest,
    ListSubmissionsResponse as ContractListSubmissionsResponse, Submission as ContractSubmission,
    UpdateSubmissionStatusBody as ContractStatusBody,
    UpdateSubmissionStatusResponse as ContractStatusResponse,
};

use crate::application::{
    matches_resume_signature, now_plus, resolve_resume_content_type, salary_amounts,
    storage_http_error, Service,
};
use crate::domain::*;
use crate::og;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const MAX_BODY_BYTES: usize = 4 << 20;
const MAX_RESUME_UPLOAD_MULTIPART_BYTES: usize = (10 << 20) + (512 << 10);

pub fn router(service: Arc<Service>) -> Router {
    let apply_limiter = Arc::new(RouteLimit::new(5, Duration::from_secs(60)));
    let applications = Router::new()
        .route("/recruit/public/apply", post(public_apply))
        .route("/careers/apply", post(legacy_apply))
        .layer(from_fn_with_state(apply_limiter, enforce))
        .with_state(service.clone());
    Router::new()
        .route(
            "/recruit/careers",
            get(list_careers)
                .post(create_career)
                .put(update_career)
                .delete(delete_career),
        )
        .route("/recruit/career/v1/submissions", get(list_submissions_v1))
        .route(
            "/recruit/career/v1/submissions/status",
            axum::routing::patch(update_submission_status_v1),
        )
        .route(
            "/recruit/customization",
            get(get_customization).put(put_customization),
        )
        .route("/recruit/submissions", get(list_submissions))
        .route("/recruit/submissions/status", put(update_submission_status))
        .route("/recruit/submissions/export", get(export_submissions))
        .route("/recruit/submissions/resume-url", get(resume_download_url))
        .route("/recruit/public/branding", get(public_branding))
        .route("/recruit/public/careers", get(public_careers))
        .route("/recruit/public/career", get(public_career))
        .route(
            "/recruit/public/resume-upload-url",
            post(public_resume_upload_url),
        )
        .route("/recruit/public/resume-upload", post(public_resume_upload))
        .route("/recruit/public/og", get(public_og))
        .route(
            "/recruit/sections",
            get(list_sections)
                .post(create_section)
                .put(update_section)
                .delete(delete_section),
        )
        .route("/recruit/sections/reorder", put(reorder_sections))
        .route(
            "/recruit/form-fields",
            get(list_form_fields)
                .post(create_form_field)
                .put(update_form_field)
                .delete(delete_form_field),
        )
        .route("/careers", get(legacy_careers))
        .with_state(service)
        .merge(applications)
}

// ── helpers ───────────────────────────────────────────────────────────

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn bad_request(message: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, message)
}

fn internal(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}

fn text_error(status: StatusCode, message: &str) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(format!("{message}\n")))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn require_permission(user: &AuthUser, permission: &str) -> Result<(), Response> {
    if user.has_app_permission(APP_RECRUIT, permission) {
        Ok(())
    } else {
        Err(permission_denied())
    }
}

async fn resolve_business(service: &Service, user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn require_job_editor(user: &AuthUser) -> Result<bool, Response> {
    if user.has_app_permission(APP_RECRUIT, "recruit:jobs:manage") {
        Ok(false)
    } else if user.has_app_permission(APP_RECRUIT, "recruit:jobs:create") {
        Ok(true)
    } else {
        Err(permission_denied())
    }
}

fn career_live_error() -> Response {
    onekit_error_response(
        StatusCode::FORBIDDEN,
        "This posting is live. Ask someone who manages postings to change it.",
    )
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

fn query_field(values: &HashMap<String, String>, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(value) = values.get(*name) {
            return Some(value.clone());
        }
    }
    None
}

fn parse_int_error(field: &str, raw: &str, error: &str) -> Response {
    let detail = if error.contains("too large") || error.contains("too small") {
        "value out of range"
    } else {
        "invalid syntax"
    };
    onekit_error_response(
        StatusCode::BAD_REQUEST,
        &format!(
            "invalid query parameter \"{field}\": strconv.ParseInt: parsing \"{raw}\": {detail}"
        ),
    )
}

fn query_i64(
    values: &HashMap<String, String>,
    field: &str,
    names: &[&str],
) -> Result<Option<i64>, Response> {
    let Some(raw) = query_field(values, names) else {
        return Ok(None);
    };
    match raw.parse::<i64>() {
        Ok(value) => Ok(Some(value)),
        Err(error) => Err(parse_int_error(field, &raw, &error.to_string())),
    }
}

fn query_string(values: &HashMap<String, String>, names: &[&str]) -> String {
    query_field(values, names).unwrap_or_default()
}

async fn read_body_bytes(
    request: Request,
    limit: usize,
    too_large: &str,
) -> Result<Bytes, Response> {
    axum::body::to_bytes(request.into_body(), limit)
        .await
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, too_large))
}

fn parse_json_bytes<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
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

async fn read_json<T: serde::de::DeserializeOwned + Default>(
    request: Request,
) -> Result<T, Response> {
    let bytes = read_body_bytes(request, MAX_BODY_BYTES, "Request body too large").await?;
    parse_json_bytes(&bytes)
}

struct MultipartData {
    fields: HashMap<String, String>,
    files: HashMap<String, (String, String, Vec<u8>)>,
}

enum MultipartFailure {
    TooLarge,
    Malformed,
}

async fn read_multipart(
    request: Request,
    max_total: usize,
) -> Result<MultipartData, MultipartFailure> {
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
    let bytes = axum::body::to_bytes(body, max_total)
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
            let value = String::from_utf8_lossy(&data).to_string();
            fields.entry(name).or_insert(value);
        }
    }
    Ok(MultipartData { fields, files })
}

fn field_value(data: &MultipartData, name: &str) -> String {
    data.fields.get(name).cloned().unwrap_or_default()
}

#[derive(Deserialize, Default)]
struct DeleteIdRequest {
    #[serde(default)]
    id: i64,
}

async fn read_delete_id(request: Request) -> Result<i64, Response> {
    let (parts, body) = request.into_parts();
    let bytes = axum::body::to_bytes(body, MAX_BODY_BYTES)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large")
        })?;
    if !bytes.is_empty() && !bytes.iter().all(u8::is_ascii_whitespace) {
        let parsed: DeleteIdRequest = parse_json_bytes(&bytes)?;
        return Ok(parsed.id);
    }
    let values = parse_query(parts.uri.query());
    Ok(query_i64(&values, "id", &["id"])?.unwrap_or(0))
}

fn is_internal_resume_key(value: &str) -> bool {
    !value.is_empty() && !value.starts_with("http://") && !value.starts_with("https://")
}

fn is_owned_resume_url(resume_url: &str, owner_id: i64, career_id: i64) -> bool {
    if !is_internal_resume_key(resume_url) {
        return true;
    }
    resume_url.starts_with(&format!("resumes/{owner_id}/{career_id}/"))
}

// ── payloads ──────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct RecruitCareerPayload {
    id: i64,
    owner_id: i64,
    slug: String,
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    requirements: String,
    salary_min: f64,
    salary_max: f64,
    salary_currency: String,
    is_published: bool,
    is_active: bool,
    created_at: String,
    updated_at: String,
}

fn career_payload(career: &RecruitCareer) -> RecruitCareerPayload {
    RecruitCareerPayload {
        id: career.id,
        owner_id: career.owner_id,
        slug: career.slug.clone(),
        title: career.title.clone(),
        department: career.department.clone(),
        location: career.location.clone(),
        employment_type: career.employment_type.clone(),
        work_mode: career.work_mode.clone(),
        seniority: career.seniority.clone(),
        details: career.details.clone(),
        requirements: career.requirements.clone(),
        salary_min: career.salary_min(),
        salary_max: career.salary_max(),
        salary_currency: career.salary_currency.clone(),
        is_published: career.is_published,
        is_active: career.is_active,
        created_at: format_time_seconds(career.created_at),
        updated_at: format_time_seconds(career.updated_at),
    }
}

#[derive(Serialize, Deserialize)]
struct CustomizationPayload {
    id: i64,
    owner_id: i64,
    slug: String,
    brand_name: String,
    tagline: String,
    about_blurb: String,
    logo_url: String,
    primary_color: String,
    accent_color: String,
    bg_color: String,
    text_color: String,
    muted_text_color: String,
    font_pairing: String,
    hero_image_url: String,
    favicon_url: String,
    template: String,
    header_html: String,
    meta_title: String,
    meta_description: String,
    privacy_url: String,
    terms_url: String,
    ga_measurement_id: String,
    meta_pixel_id: String,
    require_consent: bool,
    notification_email: String,
    email_notifications: bool,
    created_at: String,
    updated_at: String,
}

fn customization_payload(c: &Customization) -> CustomizationPayload {
    CustomizationPayload {
        id: c.id,
        owner_id: c.owner_id,
        slug: c.slug.clone(),
        brand_name: c.brand_name.clone(),
        tagline: c.tagline.clone(),
        about_blurb: c.about_blurb.clone(),
        logo_url: c.logo_url.clone(),
        primary_color: c.primary_color.clone(),
        accent_color: c.accent_color.clone(),
        bg_color: c.bg_color.clone(),
        text_color: c.text_color.clone(),
        muted_text_color: c.muted_text_color.clone(),
        font_pairing: c.font_pairing.clone(),
        hero_image_url: c.hero_image_url.clone(),
        favicon_url: c.favicon_url.clone(),
        template: c.template.clone(),
        header_html: c.header_html.clone(),
        meta_title: c.meta_title.clone(),
        meta_description: c.meta_description.clone(),
        privacy_url: c.privacy_url.clone(),
        terms_url: c.terms_url.clone(),
        ga_measurement_id: c.ga_measurement_id.clone(),
        meta_pixel_id: c.meta_pixel_id.clone(),
        require_consent: c.require_consent,
        notification_email: c.notification_email.clone(),
        email_notifications: c.email_notifications,
        created_at: format_time_seconds(c.created_at),
        updated_at: format_time_seconds(c.updated_at),
    }
}

#[derive(Serialize)]
struct SubmissionPayload {
    id: i64,
    career_id: i64,
    owner_id: i64,
    candidate_name: String,
    email: String,
    phone: String,
    resume_url: String,
    cover_letter: String,
    status: String,
    answers_json: String,
    career_title: String,
    created_at: String,
    updated_at: String,
}

fn submission_payload(s: &Submission) -> SubmissionPayload {
    SubmissionPayload {
        id: s.id,
        career_id: s.career_id,
        owner_id: s.owner_id,
        candidate_name: s.candidate_name.clone(),
        email: s.email.clone(),
        phone: s.phone.clone(),
        resume_url: s.resume_url.clone(),
        cover_letter: s.cover_letter.clone(),
        status: s.status.clone(),
        answers_json: s.answers_json.clone(),
        career_title: s.career_title.clone(),
        created_at: format_time_seconds(s.created_at),
        updated_at: format_time_seconds(s.updated_at),
    }
}

#[derive(Serialize, Deserialize)]
struct SectionPayload {
    id: i64,
    owner_id: i64,
    kind: String,
    title: String,
    body: String,
    media_url: String,
    items_json: String,
    position: i32,
    enabled: bool,
    created_at: String,
    updated_at: String,
}

fn section_payload(s: &Section) -> SectionPayload {
    SectionPayload {
        id: s.id,
        owner_id: s.owner_id,
        kind: s.kind.clone(),
        title: s.title.clone(),
        body: s.body.clone(),
        media_url: s.media_url.clone(),
        items_json: s.items_json.clone(),
        position: s.position,
        enabled: s.enabled,
        created_at: format_time_seconds(s.created_at),
        updated_at: format_time_seconds(s.updated_at),
    }
}

#[derive(Serialize)]
struct FormFieldPayload {
    id: i64,
    career_id: i64,
    owner_id: i64,
    kind: String,
    label: String,
    placeholder: String,
    required: bool,
    options_json: String,
    position: i32,
    created_at: String,
    updated_at: String,
}

fn form_field_payload(f: &FormField) -> FormFieldPayload {
    FormFieldPayload {
        id: f.id,
        career_id: f.career_id,
        owner_id: f.owner_id,
        kind: f.kind.clone(),
        label: f.label.clone(),
        placeholder: f.placeholder.clone(),
        required: f.required,
        options_json: f.options_json.clone(),
        position: f.position,
        created_at: format_time_seconds(f.created_at),
        updated_at: format_time_seconds(f.updated_at),
    }
}

#[derive(Serialize)]
struct MessageResponse {
    message: String,
}

#[derive(Serialize)]
struct ListCareersResponse {
    careers: Vec<RecruitCareerPayload>,
}

#[derive(Serialize)]
struct CareerResponse {
    career: RecruitCareerPayload,
}

#[derive(Serialize)]
struct CustomizationResponse {
    customization: Option<CustomizationPayload>,
}

#[derive(Serialize)]
struct ListSubmissionsResponse {
    submissions: Vec<SubmissionPayload>,
}

#[derive(Serialize)]
struct ExportSubmissionsResponse {
    filename: String,
    content_type: String,
    csv: String,
}

#[derive(Serialize, Deserialize)]
struct PublicCareersResponse {
    careers: Vec<RecruitCareerPayload>,
    customization: CustomizationPayload,
    sections: Vec<SectionPayload>,
}

#[derive(Serialize)]
struct PublicCareerResponse {
    career: RecruitCareerPayload,
    customization: CustomizationPayload,
    fields: Vec<FormFieldPayload>,
}

#[derive(Serialize)]
struct SubmitApplicationResponse {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct ResumeUploadURLResponse {
    upload_url: String,
    key: String,
    expires_at: String,
    max_bytes: i64,
}

#[derive(Serialize)]
struct ResumeUploadResponse {
    key: String,
    max_bytes: i64,
}

#[derive(Serialize)]
struct ResumeDownloadURLResponse {
    url: String,
    expires_at: String,
}

#[derive(Serialize)]
struct ListSectionsResponse {
    sections: Vec<SectionPayload>,
}

#[derive(Serialize)]
struct SectionResponse {
    section: SectionPayload,
}

#[derive(Serialize)]
struct ListFormFieldsResponse {
    fields: Vec<FormFieldPayload>,
}

#[derive(Serialize)]
struct FormFieldResponse {
    field: FormFieldPayload,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateCareerRequest {
    slug: String,
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    requirements: String,
    salary_min: f64,
    salary_max: f64,
    salary_currency: String,
    is_published: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateCareerRequest {
    id: i64,
    slug: String,
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    requirements: String,
    salary_min: f64,
    salary_max: f64,
    salary_currency: String,
    is_published: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PutCustomizationRequest {
    slug: String,
    brand_name: String,
    tagline: String,
    about_blurb: String,
    logo_url: String,
    primary_color: String,
    accent_color: String,
    bg_color: String,
    text_color: String,
    muted_text_color: String,
    font_pairing: String,
    hero_image_url: String,
    favicon_url: String,
    template: String,
    header_html: String,
    meta_title: String,
    meta_description: String,
    privacy_url: String,
    terms_url: String,
    ga_measurement_id: String,
    meta_pixel_id: String,
    require_consent: bool,
    notification_email: String,
    email_notifications: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateSubmissionStatusRequest {
    id: i64,
    status: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateSectionRequest {
    kind: String,
    title: String,
    body: String,
    media_url: String,
    items_json: String,
    position: i32,
    enabled: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateSectionRequest {
    id: i64,
    kind: String,
    title: String,
    body: String,
    media_url: String,
    items_json: String,
    position: i32,
    enabled: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ReorderSectionsRequest {
    ordered_ids: Vec<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct CreateFormFieldRequest {
    career_id: i64,
    kind: String,
    label: String,
    placeholder: String,
    required: bool,
    options_json: String,
    position: i32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UpdateFormFieldRequest {
    id: i64,
    career_id: i64,
    kind: String,
    label: String,
    placeholder: String,
    required: bool,
    options_json: String,
    position: i32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ResumeUploadURLRequest {
    slug: String,
    career_slug: String,
    file_name: String,
    content_type: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SubmitApplicationRequest {
    slug: String,
    career_slug: String,
    candidate_name: String,
    email: String,
    phone: String,
    resume_url: String,
    cover_letter: String,
    answers_json: String,
}

// ── careers ───────────────────────────────────────────────────────────

async fn list_careers(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:jobs:view")?;
    let business_id = resolve_business(&service, &user).await?;
    let values = parse_query(raw_query.as_deref());
    let published_only = query_string(&values, &["published_only", "publishedOnly"]);
    let careers = service
        .list_recruit_careers(
            business_id,
            published_only == "1" || published_only == "true",
        )
        .await
        .map_err(|_| internal("Failed to list careers"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListCareersResponse {
            careers: careers.iter().map(career_payload).collect(),
        },
    ))
}

async fn create_career(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: CreateCareerRequest = read_json(request).await?;
    if req.title.is_empty() {
        return Err(bad_request("Title is required"));
    }
    if req.details.is_empty() {
        return Err(bad_request("Details are required"));
    }
    let draft_only = require_job_editor(&user)?;
    let _ = draft_only;
    if req.is_published && !user.has_app_permission(APP_RECRUIT, "recruit:jobs:publish") {
        return Err(permission_denied());
    }
    let business_id = resolve_business(&service, &user).await?;
    let (salary_min, salary_max) = salary_amounts(req.salary_min, req.salary_max)
        .map_err(|message| onekit_error_response(StatusCode::BAD_REQUEST, &message))?;
    let created = service
        .create_career(RecruitCareerInput {
            owner_id: user.user_id,
            business_id,
            slug: req.slug,
            title: req.title,
            department: req.department,
            location: req.location,
            employment_type: req.employment_type,
            work_mode: req.work_mode,
            seniority: req.seniority,
            details: req.details,
            requirements: req.requirements,
            salary_min_cents: salary_min,
            salary_max_cents: salary_max,
            salary_currency: req.salary_currency,
            is_published: req.is_published,
            draft_only: false,
            ..Default::default()
        })
        .await
        .map_err(|_| internal("Failed to create career"))?;
    Ok(json_response(
        StatusCode::OK,
        &CareerResponse {
            career: career_payload(&created),
        },
    ))
}

async fn update_career(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: UpdateCareerRequest = read_json(request).await?;
    if req.id == 0 {
        return Err(bad_request("id is required"));
    }
    if req.title.is_empty() {
        return Err(bad_request("Title is required"));
    }
    let draft_only = require_job_editor(&user)?;
    if req.is_published && !user.has_app_permission(APP_RECRUIT, "recruit:jobs:publish") {
        return Err(permission_denied());
    }
    let business_id = resolve_business(&service, &user).await?;
    let (salary_min, salary_max) = salary_amounts(req.salary_min, req.salary_max)
        .map_err(|message| onekit_error_response(StatusCode::BAD_REQUEST, &message))?;
    match service
        .update_career(RecruitCareerInput {
            id: req.id,
            owner_id: user.user_id,
            business_id,
            slug: req.slug,
            title: req.title,
            department: req.department,
            location: req.location,
            employment_type: req.employment_type,
            work_mode: req.work_mode,
            seniority: req.seniority,
            details: req.details,
            requirements: req.requirements,
            salary_min_cents: salary_min,
            salary_max_cents: salary_max,
            salary_currency: req.salary_currency,
            is_published: req.is_published,
            draft_only,
        })
        .await
    {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Career updated".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Career not found",
        )),
        Err(error) if error.0 == ERR_CAREER_LIVE => Err(career_live_error()),
        Err(_) => Err(internal("Failed to update career")),
    }
}

async fn delete_career(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let id = read_delete_id(request).await?;
    if id == 0 {
        return Err(bad_request("id is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    match service.delete_career(business_id, id).await {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Career archived".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Career not found",
        )),
        Err(_) => Err(internal("Failed to archive career")),
    }
}

// ── customization ─────────────────────────────────────────────────────

async fn get_customization(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:jobs:view")?;
    let business_id = resolve_business(&service, &user).await?;
    match service.get_my_customization(business_id).await {
        Ok(custom) => Ok(json_response(
            StatusCode::OK,
            &CustomizationResponse {
                customization: Some(customization_payload(&custom)),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Ok(json_response(
            StatusCode::OK,
            &CustomizationResponse {
                customization: None,
            },
        )),
        Err(_) => Err(internal("Failed to load customization")),
    }
}

async fn put_customization(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: PutCustomizationRequest = read_json(request).await?;
    if req.slug.is_empty() {
        return Err(bad_request("Slug is required"));
    }
    if req.brand_name.is_empty() {
        return Err(bad_request("Brand name is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    match service
        .upsert_customization(CustomizationInput {
            owner_id: user.user_id,
            business_id,
            slug: req.slug,
            brand_name: req.brand_name,
            tagline: req.tagline,
            about_blurb: req.about_blurb,
            logo_url: req.logo_url,
            primary_color: req.primary_color,
            accent_color: req.accent_color,
            bg_color: req.bg_color,
            text_color: req.text_color,
            muted_text_color: req.muted_text_color,
            font_pairing: req.font_pairing,
            hero_image_url: req.hero_image_url,
            favicon_url: req.favicon_url,
            template: req.template,
            header_html: req.header_html,
            meta_title: req.meta_title,
            meta_description: req.meta_description,
            privacy_url: req.privacy_url,
            terms_url: req.terms_url,
            ga_measurement_id: req.ga_measurement_id,
            meta_pixel_id: req.meta_pixel_id,
            require_consent: req.require_consent,
            notification_email: req.notification_email,
            email_notifications: req.email_notifications,
        })
        .await
    {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Customization saved".into(),
            },
        )),
        Err(error) if error.0 == ERR_CUSTOMIZATION_CONFLICT => Err(onekit_error_response(
            StatusCode::CONFLICT,
            "Slug is already in use",
        )),
        Err(_) => Err(internal("Failed to save customization")),
    }
}

// ── submissions ───────────────────────────────────────────────────────

async fn list_submissions(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:candidates:view")?;
    let business_id = resolve_business(&service, &user).await?;
    let values = parse_query(raw_query.as_deref());
    let status = query_string(&values, &["status"]);
    let submissions = service
        .list_submissions(business_id, &status)
        .await
        .map_err(|_| internal("Failed to list submissions"))?;
    let sensitive = user.has_app_permission(APP_RECRUIT, "recruit:candidates:sensitive_view");
    let payloads = submissions
        .iter()
        .map(|submission| {
            let mut payload = submission_payload(submission);
            if !sensitive {
                payload.email.clear();
                payload.phone.clear();
                payload.resume_url.clear();
                payload.answers_json.clear();
            }
            payload
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ListSubmissionsResponse {
            submissions: payloads,
        },
    ))
}

async fn update_submission_status(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: UpdateSubmissionStatusRequest = read_json(request).await?;
    if req.id == 0 {
        return Err(bad_request("id is required"));
    }
    if req.status.is_empty() {
        return Err(bad_request("status is required"));
    }
    if !is_valid_submission_status(&req.status) {
        return Err(bad_request(
            "status must be one of: new, reviewed, interviewing, offered, hired, rejected",
        ));
    }
    require_permission(&user, "recruit:candidates:edit")?;
    let business_id = resolve_business(&service, &user).await?;
    match service
        .update_submission_status(business_id, req.id, &req.status)
        .await
    {
        Ok(()) => {
            if req.status != "new" {
                service
                    .resolve_application_notice(business_id, req.id)
                    .await;
            }
            Ok(json_response(
                StatusCode::OK,
                &MessageResponse {
                    message: "Submission updated".into(),
                },
            ))
        }
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Submission not found",
        )),
        Err(_) => Err(internal("Failed to update submission status")),
    }
}

fn csv_cell(value: &str) -> String {
    if value.is_empty() {
        return value.to_string();
    }
    let first = value.chars().next().unwrap_or('\0');
    if matches!(first, '=' | '+' | '-' | '@' | '\t' | '\r') {
        return format!("'{value}");
    }
    value.to_string()
}

fn csv_field(value: &str) -> String {
    let needs_quotes = value == "\\."
        || value.chars().next().is_some_and(|c| c.is_whitespace())
        || value.contains([',', '"', '\r', '\n']);
    if !needs_quotes {
        return value.to_string();
    }
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn csv_row(values: &[String]) -> String {
    let cells: Vec<String> = values
        .iter()
        .map(|value| csv_field(&csv_cell(value)))
        .collect();
    format!("{}\n", cells.join(","))
}

async fn export_submissions(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:candidates:export")?;
    let business_id = resolve_business(&service, &user).await?;
    let values = parse_query(raw_query.as_deref());
    let status = query_string(&values, &["status"]);
    let mut body = String::new();
    body.push_str("id,career_id,candidate_name,email,phone,resume_url,status,created_at\n");
    let mut offset: i32 = 0;
    loop {
        let page = service
            .list_submissions_page(business_id, &status, 200, offset)
            .await
            .map_err(|_| internal("Failed to export submissions"))?;
        for submission in &page {
            body.push_str(&csv_row(&[
                submission.id.to_string(),
                submission.career_id.to_string(),
                submission.candidate_name.clone(),
                submission.email.clone(),
                submission.phone.clone(),
                submission.resume_url.clone(),
                submission.status.clone(),
                format_time_seconds(submission.created_at),
            ]));
        }
        if page.len() < 200 {
            break;
        }
        offset = match offset.checked_add(200) {
            Some(value) => value,
            None => break,
        };
    }
    Ok(json_response(
        StatusCode::OK,
        &ExportSubmissionsResponse {
            filename: "recruit_candidates.csv".into(),
            content_type: "text/csv".into(),
            csv: body,
        },
    ))
}

async fn resume_download_url(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    let values = parse_query(raw_query.as_deref());
    let submission_id = query_i64(&values, "submission_id", &["submission_id"])?.unwrap_or(0);
    if submission_id == 0 {
        return Err(bad_request("submission_id is required"));
    }
    require_permission(&user, "recruit:candidates:sensitive_view")?;
    let business_id = resolve_business(&service, &user).await?;
    let resume_key = match service
        .get_submission_resume_url(business_id, submission_id)
        .await
    {
        Ok(value) => value,
        Err(error) if error.0 == ERR_NOT_FOUND => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Submission not found or has no resume",
            ))
        }
        Err(_) => return Err(internal("Failed to locate submission")),
    };
    if resume_key.is_empty() {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Submission not found or has no resume",
        ));
    }
    if resume_key.starts_with("http://") || resume_key.starts_with("https://") {
        let is_cdn = service
            .file_links
            .as_ref()
            .is_some_and(|links| links.is_file(&resume_key));
        if is_cdn {
            match service.sign_cdn_resume(business_id, &resume_key).await {
                Err(_) => {
                    return Err(internal("Failed to generate resume URL"));
                }
                Ok(None) => {
                    return Err(onekit_error_response(
                        StatusCode::NOT_FOUND,
                        "Submission not found or has no resume",
                    ))
                }
                Ok(Some(url)) => {
                    return Ok(json_response(
                        StatusCode::OK,
                        &ResumeDownloadURLResponse {
                            url,
                            expires_at: now_plus(3600),
                        },
                    ))
                }
            }
        }
        return Ok(json_response(
            StatusCode::OK,
            &ResumeDownloadURLResponse {
                url: resume_key,
                expires_at: now_plus(24 * 3600),
            },
        ));
    }
    let client = Service::open_storage().map_err(|error| {
        let (status, message) = storage_http_error(&error);
        onekit_error_response(status, &message)
    })?;
    let url = client
        .presign_download(&resume_key, std::time::Duration::from_secs(3600))
        .await
        .map_err(|_| internal("Failed to generate resume URL"))?;
    Ok(json_response(
        StatusCode::OK,
        &ResumeDownloadURLResponse {
            url,
            expires_at: now_plus(3600),
        },
    ))
}

// ── public recruit site ───────────────────────────────────────────────

async fn public_branding(
    State(service): State<Arc<Service>>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    let values = parse_query(raw_query.as_deref());
    let slug = query_string(&values, &["slug"]);
    if slug.is_empty() {
        return Err(bad_request("slug is required"));
    }
    match service.get_customization_by_slug(&slug).await {
        Ok(custom) => Ok(json_response(
            StatusCode::OK,
            &CustomizationResponse {
                customization: Some(customization_payload(&custom)),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Careers page not found",
        )),
        Err(_) => Err(internal("Failed to load branding")),
    }
}

async fn public_careers(
    State(service): State<Arc<Service>>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    let values = parse_query(raw_query.as_deref());
    let slug = query_string(&values, &["slug"]);
    if slug.is_empty() {
        return Err(bad_request("slug is required"));
    }
    let custom = match service.get_customization_by_slug(&slug).await {
        Ok(value) => value,
        Err(error) if error.0 == ERR_NOT_FOUND => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Careers page not found",
            ))
        }
        Err(_) => return Err(internal("Failed to load careers")),
    };
    let cache_key = format!("cache:careers_public:{}:list", custom.business_id);
    if let Some(backplane) = &service.backplane {
        if let Some(raw) = backplane.cached_string(&cache_key).await {
            if let Ok(cached) = serde_json::from_str::<PublicCareersResponse>(&raw) {
                return Ok(json_response(StatusCode::OK, &cached));
            }
        }
    }
    let careers = service
        .list_recruit_careers(custom.business_id, true)
        .await
        .map_err(|_| internal("Failed to load careers"))?;
    let sections = service
        .list_sections(custom.business_id, true)
        .await
        .unwrap_or_default();
    let response = PublicCareersResponse {
        careers: careers.iter().map(career_payload).collect(),
        customization: customization_payload(&custom),
        sections: sections.iter().map(section_payload).collect(),
    };
    if let Some(backplane) = &service.backplane {
        if let Ok(raw) = serde_json::to_string(&response) {
            backplane
                .cache_string(&cache_key, &raw, std::time::Duration::from_secs(3 * 60))
                .await;
        }
    }
    Ok(json_response(StatusCode::OK, &response))
}

async fn public_career(
    State(service): State<Arc<Service>>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    let values = parse_query(raw_query.as_deref());
    let slug = query_string(&values, &["slug"]);
    let career_slug = query_string(&values, &["career_slug"]);
    if slug.is_empty() || career_slug.is_empty() {
        return Err(bad_request("slug and career_slug are required"));
    }
    let custom = match service.get_customization_by_slug(&slug).await {
        Ok(value) => value,
        Err(error) if error.0 == ERR_NOT_FOUND => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Careers page not found",
            ))
        }
        Err(_) => return Err(internal("Failed to load career")),
    };
    let career = match service
        .get_career_by_slug(custom.business_id, &career_slug)
        .await
    {
        Ok(career) if career.is_published => career,
        _ => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Role not found",
            ));
        }
    };
    let fields = service
        .list_form_fields_by_career(career.id)
        .await
        .unwrap_or_default();
    Ok(json_response(
        StatusCode::OK,
        &PublicCareerResponse {
            career: career_payload(&career),
            customization: customization_payload(&custom),
            fields: fields.iter().map(form_field_payload).collect(),
        },
    ))
}

fn valid_email_address(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed != value || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = trimmed.split_once('@') else {
        return false;
    };
    if local.is_empty()
        || domain.is_empty()
        || local.contains('@')
        || domain.contains('@')
        || local.starts_with('.')
        || local.ends_with('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || trimmed.contains('<')
        || trimmed.contains('>')
    {
        return false;
    }
    true
}

async fn public_apply(
    State(service): State<Arc<Service>>,
    request: Request,
) -> Result<Response, Response> {
    let req: SubmitApplicationRequest = read_json(request).await?;
    if req.slug.is_empty() || req.career_slug.is_empty() {
        return Err(bad_request("slug and career_slug are required"));
    }
    if req.candidate_name.is_empty() {
        return Err(bad_request("Name is required"));
    }
    if req.email.is_empty() {
        return Err(bad_request("Email is required"));
    }
    if req.candidate_name.chars().count() > 160 {
        return Err(bad_request("Name is too long"));
    }
    if req.email.len() > 160 {
        return Err(bad_request("Email is too long"));
    }
    if !valid_email_address(&req.email) {
        return Err(bad_request("Email is not valid"));
    }
    if req.phone.chars().count() > 40 {
        return Err(bad_request("Phone number is too long"));
    }
    if req.resume_url.len() > 500 {
        return Err(bad_request("Resume link is too long"));
    }
    if req.cover_letter.chars().count() > 20000 {
        return Err(bad_request("Cover letter is too long"));
    }
    if !req.answers_json.is_empty() {
        if req.answers_json.len() > 64 * 1024 {
            return Err(bad_request("Answers are too long"));
        }
        match serde_json::from_str::<serde_json::Value>(&req.answers_json) {
            Ok(serde_json::Value::Object(_)) | Ok(serde_json::Value::Null) => {}
            _ => return Err(bad_request("Answers must be a JSON object")),
        }
    }
    let custom = service
        .get_customization_by_slug(&req.slug)
        .await
        .map_err(|_| onekit_error_response(StatusCode::NOT_FOUND, "Careers page not found"))?;
    let career = match service
        .get_career_by_slug(custom.business_id, &req.career_slug)
        .await
    {
        Ok(career) if career.is_published => career,
        _ => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Role not found or no longer open",
            ))
        }
    };
    if !is_owned_resume_url(&req.resume_url, custom.owner_id, career.id) {
        return Err(bad_request("Resume does not belong to this role"));
    }
    if is_internal_resume_key(&req.resume_url) {
        let client = Service::open_storage().map_err(|error| {
            let (status, message) = storage_http_error(&error);
            onekit_error_response(status, &message)
        })?;
        let metadata = client
            .metadata(&req.resume_url)
            .await
            .map_err(|_| bad_request("Resume upload was not found"))?;
        if !storage::allowed_resume_content_type(&metadata.content_type) {
            return Err(bad_request("Only PDF or Word resumes are accepted"));
        }
        if metadata.size > storage::MAX_RESUME_BYTES {
            return Err(bad_request("Resume must be 10 MB or smaller"));
        }
    }
    let id = service
        .create_submission(SubmissionInput {
            career_id: career.id,
            owner_id: custom.owner_id,
            business_id: custom.business_id,
            candidate_name: req.candidate_name.clone(),
            email: req.email.clone(),
            phone: req.phone.clone(),
            resume_url: req.resume_url.clone(),
            cover_letter: req.cover_letter.clone(),
            answers_json: req.answers_json.clone(),
        })
        .await
        .map_err(|_| internal("Failed to submit application"))?;
    let submission = Submission {
        id,
        career_id: career.id,
        owner_id: custom.owner_id,
        business_id: custom.business_id,
        candidate_name: req.candidate_name.clone(),
        email: req.email.clone(),
        phone: req.phone.clone(),
        resume_url: req.resume_url.clone(),
        cover_letter: req.cover_letter.clone(),
        answers_json: req.answers_json.clone(),
        status: "new".into(),
        ..Default::default()
    };
    service.send_submission_emails(
        submission,
        career.clone(),
        custom.clone(),
        req.candidate_name.clone(),
        req.email.clone(),
        "https://recruit.rtylr.com/admin/submissions".into(),
    );
    service
        .notify_new_application(ApplicationNotice {
            business_id: custom.business_id,
            submission_id: id,
            career_title: career.title.clone(),
            candidate_name: req.candidate_name.clone(),
        })
        .await;
    Ok(json_response(
        StatusCode::OK,
        &SubmitApplicationResponse {
            id,
            message: "Application received".into(),
        },
    ))
}

async fn public_resume_upload_url(
    State(service): State<Arc<Service>>,
    request: Request,
) -> Result<Response, Response> {
    let req: ResumeUploadURLRequest = read_json(request).await?;
    if req.slug.is_empty() || req.career_slug.is_empty() {
        return Err(bad_request("slug and career_slug are required"));
    }
    if req.file_name.is_empty() {
        return Err(bad_request("file_name is required"));
    }
    if req.content_type.is_empty() {
        return Err(bad_request("content_type is required"));
    }
    if !storage::allowed_resume_content_type(&req.content_type) {
        return Err(bad_request("Only PDF or Word resumes are accepted"));
    }
    let custom = service
        .get_customization_by_slug(&req.slug)
        .await
        .map_err(|_| onekit_error_response(StatusCode::NOT_FOUND, "Careers page not found"))?;
    let career = match service
        .get_career_by_slug(custom.business_id, &req.career_slug)
        .await
    {
        Ok(career) if career.is_published => career,
        _ => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Role not found or no longer open",
            ))
        }
    };
    let client = Service::open_storage().map_err(|error| {
        let (status, message) = storage_http_error(&error);
        onekit_error_response(status, &message)
    })?;
    let safe_name = storage::sanitize_object_key(&req.file_name);
    let key = format!(
        "resumes/{}/{}/{}-{safe_name}",
        custom.owner_id,
        career.id,
        uuid::Uuid::new_v4()
    );
    let upload_url = client
        .presign_upload(
            &key,
            &req.content_type,
            0,
            std::time::Duration::from_secs(15 * 60),
        )
        .await
        .map_err(|_| internal("Failed to generate upload URL"))?;
    Ok(json_response(
        StatusCode::OK,
        &ResumeUploadURLResponse {
            upload_url,
            key,
            expires_at: now_plus(15 * 60),
            max_bytes: storage::MAX_RESUME_BYTES,
        },
    ))
}

async fn public_resume_upload(
    State(service): State<Arc<Service>>,
    request: Request,
) -> Result<Response, Response> {
    let data = match read_multipart(request, MAX_RESUME_UPLOAD_MULTIPART_BYTES).await {
        Ok(data) => data,
        Err(MultipartFailure::TooLarge) => {
            return Err(onekit_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Resume must be 10 MB or smaller",
            ))
        }
        Err(MultipartFailure::Malformed) => {
            return Err(bad_request("Invalid multipart form"));
        }
    };
    let slug = field_value(&data, "slug").trim().to_string();
    let career_slug = field_value(&data, "career_slug").trim().to_string();
    if slug.is_empty() || career_slug.is_empty() {
        return Err(bad_request("slug and career_slug are required"));
    }
    let Some((file_name, content_type, bytes)) = data.files.get("file") else {
        return Err(bad_request("file is required"));
    };
    if bytes.is_empty() {
        return Err(bad_request("Resume file is empty"));
    }
    if bytes.len() as i64 > storage::MAX_RESUME_BYTES {
        return Err(onekit_error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Resume must be 10 MB or smaller",
        ));
    }
    let content_type = resolve_resume_content_type(content_type, file_name);
    if !storage::allowed_resume_content_type(&content_type) {
        return Err(bad_request("Only PDF or Word resumes are accepted"));
    }
    let head = &bytes[..bytes.len().min(512)];
    if !matches_resume_signature(&content_type, head) {
        return Err(bad_request("Only PDF or Word resumes are accepted"));
    }
    let custom = service
        .get_customization_by_slug(&slug)
        .await
        .map_err(|_| onekit_error_response(StatusCode::NOT_FOUND, "Careers page not found"))?;
    let career = match service
        .get_career_by_slug(custom.business_id, &career_slug)
        .await
    {
        Ok(career) if career.is_published => career,
        _ => {
            return Err(onekit_error_response(
                StatusCode::NOT_FOUND,
                "Role not found or no longer open",
            ))
        }
    };
    let client = Service::open_storage().map_err(|error| {
        let (status, message) = storage_http_error(&error);
        onekit_error_response(status, &message)
    })?;
    let safe_name = storage::sanitize_object_key(file_name);
    let key = format!(
        "resumes/{}/{}/{}-{safe_name}",
        custom.owner_id,
        career.id,
        uuid::Uuid::new_v4()
    );
    client
        .upload(&key, &content_type, Bytes::from(bytes.clone()))
        .await
        .map_err(|_| internal("Failed to upload resume"))?;
    Ok(json_response(
        StatusCode::OK,
        &ResumeUploadResponse {
            key,
            max_bytes: storage::MAX_RESUME_BYTES,
        },
    ))
}

async fn public_og(State(service): State<Arc<Service>>, request: Request) -> Response {
    let slug = {
        let values = parse_query(request.uri().query());
        query_string(&values, &["slug"]).trim().to_string()
    };
    if slug.is_empty() {
        return text_error(StatusCode::BAD_REQUEST, "slug is required");
    }
    let custom = match service.get_customization_by_slug(&slug).await {
        Ok(value) => value,
        Err(_) => return text_error(StatusCode::NOT_FOUND, "Careers page not found"),
    };
    let etag = og::etag(&custom);
    let if_none_match = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    if if_none_match == etag {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    let png: Vec<u8> = match og::render(&custom) {
        Ok(bytes) => bytes,
        Err(_) => {
            return text_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to render preview",
            )
        }
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(
            header::CACHE_CONTROL,
            "public, max-age=3600, s-maxage=86400",
        )
        .header(
            header::ETAG,
            HeaderValue::from_str(&etag).unwrap_or(HeaderValue::from_static("\"\"")),
        )
        .body(Body::from(png))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// ── sections ──────────────────────────────────────────────────────────

async fn list_sections(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:jobs:view")?;
    let business_id = resolve_business(&service, &user).await?;
    let sections = service
        .list_sections(business_id, false)
        .await
        .map_err(|_| internal("Failed to list sections"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListSectionsResponse {
            sections: sections.iter().map(section_payload).collect(),
        },
    ))
}

async fn create_section(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: CreateSectionRequest = read_json(request).await?;
    if req.kind.is_empty() {
        return Err(bad_request("kind is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    let id = service
        .create_section(SectionInput {
            owner_id: user.user_id,
            business_id,
            kind: req.kind,
            title: req.title,
            body: req.body,
            media_url: req.media_url,
            items_json: req.items_json,
            position: req.position,
            enabled: req.enabled,
            ..Default::default()
        })
        .await
        .map_err(|_| internal("Failed to create section"))?;
    let section = service
        .get_section(business_id, id)
        .await
        .map_err(|_| internal("Failed to load created section"))?;
    Ok(json_response(
        StatusCode::OK,
        &SectionResponse {
            section: section_payload(&section),
        },
    ))
}

async fn update_section(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: UpdateSectionRequest = read_json(request).await?;
    if req.id == 0 {
        return Err(bad_request("id is required"));
    }
    if req.kind.is_empty() {
        return Err(bad_request("kind is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    match service
        .update_section(SectionInput {
            id: req.id,
            owner_id: user.user_id,
            business_id,
            kind: req.kind,
            title: req.title,
            body: req.body,
            media_url: req.media_url,
            items_json: req.items_json,
            position: req.position,
            enabled: req.enabled,
        })
        .await
    {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Section saved".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Section not found",
        )),
        Err(_) => Err(internal("Failed to update section")),
    }
}

async fn delete_section(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let id = read_delete_id(request).await?;
    if id == 0 {
        return Err(bad_request("id is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    match service.delete_section(business_id, id).await {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Section deleted".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Section not found",
        )),
        Err(_) => Err(internal("Failed to delete section")),
    }
}

async fn reorder_sections(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: ReorderSectionsRequest = read_json(request).await?;
    if req.ordered_ids.is_empty() {
        return Err(bad_request("ordered_ids is required"));
    }
    require_permission(&user, "recruit:jobs:manage")?;
    let business_id = resolve_business(&service, &user).await?;
    service
        .reorder_sections(business_id, &req.ordered_ids)
        .await
        .map_err(|_| internal("Failed to reorder sections"))?;
    Ok(json_response(
        StatusCode::OK,
        &MessageResponse {
            message: "Order saved".into(),
        },
    ))
}

// ── form fields ───────────────────────────────────────────────────────

async fn list_form_fields(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    let values = parse_query(raw_query.as_deref());
    let career_id =
        query_i64(&values, "career_id", &["career_id", "careerId", "careerid"])?.unwrap_or(0);
    if career_id == 0 {
        return Err(bad_request("career_id is required"));
    }
    require_permission(&user, "recruit:jobs:view")?;
    let business_id = resolve_business(&service, &user).await?;
    let fields = service
        .list_form_fields(business_id, career_id)
        .await
        .map_err(|_| internal("Failed to list form fields"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListFormFieldsResponse {
            fields: fields.iter().map(form_field_payload).collect(),
        },
    ))
}

async fn create_form_field(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: CreateFormFieldRequest = read_json(request).await?;
    if req.career_id == 0 {
        return Err(bad_request("career_id is required"));
    }
    if req.kind.is_empty() {
        return Err(bad_request("kind is required"));
    }
    if req.label.is_empty() {
        return Err(bad_request("label is required"));
    }
    let draft_only = require_job_editor(&user)?;
    let business_id = resolve_business(&service, &user).await?;
    let field_id = match service
        .create_form_field(FormFieldInput {
            career_id: req.career_id,
            owner_id: user.user_id,
            business_id,
            kind: req.kind,
            label: req.label,
            placeholder: req.placeholder,
            required: req.required,
            options_json: req.options_json,
            position: req.position,
            draft_only,
            ..Default::default()
        })
        .await
    {
        Ok(id) => id,
        Err(error) if error.0 == ERR_CAREER_LIVE => return Err(career_live_error()),
        Err(_) => return Err(internal("Failed to create field")),
    };
    let field = service
        .get_form_field(business_id, field_id)
        .await
        .map_err(|_| internal("Failed to load created field"))?;
    Ok(json_response(
        StatusCode::OK,
        &FormFieldResponse {
            field: form_field_payload(&field),
        },
    ))
}

async fn update_form_field(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: UpdateFormFieldRequest = read_json(request).await?;
    if req.id == 0 {
        return Err(bad_request("id is required"));
    }
    if req.label.is_empty() {
        return Err(bad_request("label is required"));
    }
    let draft_only = require_job_editor(&user)?;
    let business_id = resolve_business(&service, &user).await?;
    match service
        .update_form_field(FormFieldInput {
            id: req.id,
            career_id: req.career_id,
            owner_id: user.user_id,
            business_id,
            kind: req.kind,
            label: req.label,
            placeholder: req.placeholder,
            required: req.required,
            options_json: req.options_json,
            position: req.position,
            draft_only,
        })
        .await
    {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Field saved".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Field not found",
        )),
        Err(error) if error.0 == ERR_CAREER_LIVE => Err(career_live_error()),
        Err(_) => Err(internal("Failed to update field")),
    }
}

async fn delete_form_field(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let id = read_delete_id(request).await?;
    if id == 0 {
        return Err(bad_request("id is required"));
    }
    let draft_only = require_job_editor(&user)?;
    let business_id = resolve_business(&service, &user).await?;
    match service.delete_form_field(business_id, id, draft_only).await {
        Ok(()) => Ok(json_response(
            StatusCode::OK,
            &MessageResponse {
                message: "Field deleted".into(),
            },
        )),
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Field not found",
        )),
        Err(error) if error.0 == ERR_CAREER_LIVE => Err(career_live_error()),
        Err(_) => Err(internal("Failed to delete field")),
    }
}

// ── typed recruit career contract ─────────────────────────────────────

async fn list_submissions_v1(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, Response> {
    require_permission(&user, "recruit:candidates:view")?;
    let business_id = resolve_business(&service, &user).await?;
    let values = parse_query(raw_query.as_deref());
    let parse_query_i64 = |name: &str| -> Result<i64, Response> {
        match values.get(name) {
            None => Ok(0),
            Some(raw) => raw.parse::<i64>().map_err(|_| {
                onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("invalid query parameter {name}: must be an integer"),
                )
            }),
        }
    };
    let page = parse_query_i64("page")?;
    let page_size = parse_query_i64("page_size")?;
    let request = ContractListSubmissionsRequest { page, page_size };
    if let Err(error) = request.validate() {
        return Err(contract_validation_error(&[error.to_string()]));
    }
    let (rows, total) = service
        .list_submissions_paginated(business_id, request.page, request.page_size)
        .await
        .map_err(|_| internal("Failed to list submissions"))?;
    let page = if request.page < 1 { 1 } else { request.page };
    let page_size = if request.page_size <= 0 {
        50
    } else if request.page_size > 500 {
        500
    } else {
        request.page_size
    };
    let sensitive = user.has_app_permission(APP_RECRUIT, "recruit:candidates:sensitive_view");
    let submissions = rows
        .into_iter()
        .map(|row| {
            let mut payload = ContractSubmission {
                id: row.id,
                career_id: row.career_id,
                candidate_name: row.candidate_name,
                email: row.email,
                phone: row.phone,
                resume_url: row.resume_url,
                cover_letter: row.cover_letter,
                status: row.status,
                career_title: row.career_title,
                created_at: format_time_seconds(row.created_at),
                updated_at: format_time_seconds(row.updated_at),
            };
            if !sensitive {
                payload.email.clear();
                payload.phone.clear();
                payload.resume_url.clear();
            }
            payload
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ContractListSubmissionsResponse {
            submissions,
            total,
            page,
            page_size,
        },
    ))
}

fn contract_validation_error(violations: &[String]) -> Response {
    json_response(
        StatusCode::BAD_REQUEST,
        &serde_json::json!({
            "message": violations.join("; "),
            "violations": violations,
        }),
    )
}

async fn update_submission_status_v1(
    State(service): State<Arc<Service>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let bytes = axum::body::to_bytes(request.into_body(), MAX_BODY_BYTES)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        })?;
    let body: Option<Box<ContractStatusBody>> = if bytes.iter().all(u8::is_ascii_whitespace) {
        None
    } else {
        match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(error) if error.is_syntax() || error.is_eof() => {
                return Err(onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    &format!("invalid JSON: {error}"),
                ))
            }
            Err(_) => {
                return Err(onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "invalid request body",
                ))
            }
        }
    };
    let Some(body) = body else {
        return Err(bad_request("body: is required"));
    };
    let mut body_violations = Vec::new();
    if body.id.is_none() {
        body_violations.push("id is required".to_string());
    } else if body.id.unwrap_or(0) <= 0 {
        body_violations.push("id must be greater than 0".to_string());
    }
    if body.status.is_empty() {
        body_violations.push("status is required".to_string());
    }
    if !body_violations.is_empty() {
        let wrapped = vec![format!("body: {}", body_violations.join("; "))];
        return Err(contract_validation_error(&wrapped));
    }
    let id = body.id.unwrap_or(0);
    let status = body.status;
    let allowed = [
        "pending",
        "reviewing",
        "interview",
        "offer",
        "hired",
        "rejected",
        "new",
        "reviewed",
        "interviewing",
        "offered",
    ];
    if !allowed.contains(&status.as_str()) {
        return Err(bad_request(
            "status must be one of: pending, reviewing, interview, offer, hired, rejected",
        ));
    }
    require_permission(&user, "recruit:candidates:edit")?;
    let business_id = resolve_business(&service, &user).await?;
    match service
        .update_submission_status(business_id, id, &status)
        .await
    {
        Ok(()) => {
            if status != "new" {
                service.resolve_application_notice(business_id, id).await;
            }
            Ok(json_response(
                StatusCode::OK,
                &ContractStatusResponse {
                    message: "Submission updated".into(),
                },
            ))
        }
        Err(error) if error.0 == ERR_NOT_FOUND => Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Submission not found",
        )),
        Err(_) => Err(internal("Failed to update submission status")),
    }
}

// ── legacy voxire corporate careers ──────────────────────────────────

#[derive(Serialize)]
struct LegacyCareerPayload {
    id: i64,
    title: String,
    department: String,
    location: String,
    employment_type: String,
    work_mode: String,
    seniority: String,
    details: String,
    is_active: bool,
}

async fn legacy_careers(State(service): State<Arc<Service>>) -> Response {
    match service.get_active_careers().await {
        Ok(careers) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "careers": careers.iter().map(|career| LegacyCareerPayload {
                    id: career.id,
                    title: career.title.clone(),
                    department: career.department.clone(),
                    location: career.location.clone(),
                    employment_type: career.employment_type.clone(),
                    work_mode: career.work_mode.clone(),
                    seniority: career.seniority.clone(),
                    details: career.details.clone(),
                    is_active: career.is_active,
                }).collect::<Vec<_>>()
            }),
        ),
        Err(_) => internal("Failed to get active careers"),
    }
}

async fn legacy_apply(State(service): State<Arc<Service>>, request: Request) -> Response {
    let data = match read_multipart(request, (5 << 20) + (512 << 10)).await {
        Ok(data) => data,
        Err(MultipartFailure::TooLarge) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Upload is too large")
        }
        Err(MultipartFailure::Malformed) => return bad_request("Invalid multipart form"),
    };
    let name = field_value(&data, "name").trim().to_string();
    let email = field_value(&data, "email").trim().to_string();
    if name.is_empty() {
        return bad_request("name is required");
    }
    if email.is_empty() {
        return bad_request("email is required");
    }
    if !valid_email_address(&email) || email.len() > 160 {
        return bad_request("email is not valid");
    }
    if name.chars().count() > 160 {
        return bad_request("name is too long");
    }
    let job_id_raw = field_value(&data, "job_id").trim().to_string();
    let mut job_id = 0i64;
    if !job_id_raw.is_empty() {
        match job_id_raw.parse::<i64>() {
            Ok(value) => job_id = value,
            Err(_) => return bad_request("job_id must be a number"),
        }
    }
    if job_id <= 0 {
        return bad_request("job_id is required");
    }
    let mut input = ApplicationInput {
        job_id,
        name,
        email,
        phone: field_value(&data, "phone").trim().to_string(),
        work_history: field_value(&data, "work_history"),
        education: field_value(&data, "education"),
        experience_summary: field_value(&data, "experience_summary"),
        cover_letter: field_value(&data, "cover_letter"),
        cv_key: String::new(),
    };
    if let Some((file_name, content_type, bytes)) = data.files.get("cv") {
        if bytes.len() as i64 > (5 << 20) {
            return onekit_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "CV must be 5 MB or smaller",
            );
        }
        let mut effective_type = content_type.clone();
        if effective_type.is_empty() || effective_type == "application/octet-stream" {
            let lower = file_name.to_lowercase();
            effective_type = if lower.ends_with(".pdf") {
                "application/pdf".into()
            } else if lower.ends_with(".docx") {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document".into()
            } else if lower.ends_with(".doc") {
                "application/msword".into()
            } else {
                effective_type
            };
        }
        if !storage::allowed_resume_content_type(&effective_type) {
            return bad_request("Only PDF or Word CVs are accepted");
        }
        if let Ok(client) = Service::open_storage() {
            let safe_name = storage::sanitize_object_key(file_name);
            let key = format!(
                "voxire/applications/{job_id}/{}-{safe_name}",
                uuid::Uuid::new_v4()
            );
            if client
                .upload(&key, &effective_type, Bytes::from(bytes.clone()))
                .await
                .is_ok()
            {
                input.cv_key = key;
            }
        }
    }
    match service.save_application(input).await {
        Ok(id) => json_response(
            StatusCode::OK,
            &serde_json::json!({
                "id": id,
                "message": "Application received",
                "status": "success",
            }),
        ),
        Err(_) => internal("Failed to submit application"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_matches_go_cases() {
        for (input, want) in [
            ("Senior Engineer", "senior-engineer"),
            ("  spaced  out  ", "spaced-out"),
            ("Mixed-CASE & symbols!!!", "mixed-case-symbols"),
            ("---leading-trailing---", "leading-trailing"),
            ("a   b   c", "a-b-c"),
            ("Café", "caf"),
            ("مهند برمجيات", "slug-aa4afb8ffe4341f5"),
            ("", "slug-e3b0c44298fc1c14"),
        ] {
            assert_eq!(crate::domain::slugify(input), want, "slugify({input:?})");
        }
    }

    #[test]
    fn owned_resume_url_checks_generated_prefix() {
        assert!(is_owned_resume_url("", 21, 34));
        assert!(is_owned_resume_url(
            "https://files.example.com/resume.pdf",
            21,
            34
        ));
        assert!(is_owned_resume_url("resumes/21/34/uuid-resume.pdf", 21, 34));
        assert!(!is_owned_resume_url(
            "resumes/22/34/uuid-resume.pdf",
            21,
            34
        ));
        assert!(!is_owned_resume_url(
            "resumes/21/35/uuid-resume.pdf",
            21,
            34
        ));
        assert!(!is_owned_resume_url("private/resume.pdf", 21, 34));
    }

    #[test]
    fn resume_signature_checks_known_magic_bytes() {
        assert!(matches_resume_signature("application/pdf", b"%PDF-1.7"));
        assert!(matches_resume_signature(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            b"PK\x03\x04rest"
        ));
        assert!(!matches_resume_signature("application/pdf", b"<html>"));
        assert!(!matches_resume_signature("text/plain", b"%PDF-1.7"));
    }

    #[test]
    fn csv_export_escapes_formula_cells_and_quotes() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "'=HYPERLINK(\"x\")");
        assert_eq!(csv_cell("+1 555"), "'+1 555");
        assert_eq!(csv_cell("\tcmd"), "'\tcmd");
        assert_eq!(csv_cell("a=b"), "a=b");
        assert_eq!(
            csv_row(&["ok".to_string(), "a,b".to_string()]),
            "ok,\"a,b\"\n"
        );
        assert_eq!(csv_row(&["a\"b".to_string()]), "\"a\"\"b\"\n");
    }

    #[test]
    fn og_etag_changes_with_muted_text_color() {
        let before = Customization {
            muted_text_color: "#6b7280".into(),
            ..Default::default()
        };
        let after = Customization {
            muted_text_color: "#ef4444".into(),
            ..Default::default()
        };
        assert_ne!(og::etag(&after), og::etag(&before));
        assert!(og::etag(&after).starts_with('"'));
        assert!(og::etag(&after).ends_with('"'));
    }
}
