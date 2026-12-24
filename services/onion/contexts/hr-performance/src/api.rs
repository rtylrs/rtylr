use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_HR;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use serde::{Deserialize, Deserializer, Serialize};
use voxie_contracts::contracts::hr::performance::v1::types::{
    CreateReviewCycleResponse, ListGoalsResponse, ListReviewCyclesResponse,
    OpenReviewCycleResponse, PerformanceReviewPayload, ReviewCyclePayload, ReviewGoalPayload,
    SubmitReviewResponse,
};

use crate::application::PerformanceService;
use crate::domain::{
    parse_date_strict, CreateGoalParams, CreateReviewCycleParams, PerformanceConfigRecord,
    PerformanceError, PerformanceReviewRecord, ReviewCycleRecord, ReviewGoalRecord,
    UpdateGoalParams, UpsertConfigParams, PERMISSION_MANAGE_PERFORMANCE,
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

pub fn router(service: Arc<PerformanceService>) -> Router {
    Router::new()
        .route("/hr/performance/config", get(get_config).put(upsert_config))
        .route("/hr/performance/cycles/{id}", get(get_cycle))
        .route(
            "/hr/performance/cycles/{id}/open",
            axum::routing::post(open_cycle),
        )
        .route("/hr/performance/goals", axum::routing::post(create_goal))
        .route(
            "/hr/performance/goals/{id}",
            axum::routing::put(update_goal),
        )
        .route("/hr/performance/reviews", get(list_reviews))
        .route(
            "/hr/performance/reviews/{id}/submit",
            axum::routing::post(submit_review),
        )
        .route(
            "/hr/performance/reviews/{id}/share",
            axum::routing::post(share_review),
        )
        .route(
            "/hr/performance/v1/review-cycles",
            get(list_review_cycles_v1).post(create_review_cycle_v1),
        )
        .route(
            "/hr/performance/v1/review-cycles/open",
            axum::routing::post(open_review_cycle_v1),
        )
        .route("/hr/performance/v1/goals", get(list_goals_v1))
        .route(
            "/hr/performance/v1/reviews",
            axum::routing::post(submit_review_v1),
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
    service: &PerformanceService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    require_authenticated(auth_user)?;
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn require_manage_permission(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0
        || (!auth_user.has_app_permission(APP_HR, PERMISSION_MANAGE_PERFORMANCE)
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

fn zero_unix() -> i64 {
    -62_135_596_800
}

fn unix_from_option(value: Option<chrono::NaiveDateTime>) -> i64 {
    value
        .map(|time| time.and_utc().timestamp())
        .unwrap_or_else(zero_unix)
}

fn format_rfc3339(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

#[derive(Serialize)]
struct ConfigPayload {
    id: i64,
    owner_id: i64,
    business_id: i64,
    rating_scale_type: String,
    rating_min: i32,
    rating_max: i32,
    rating_labels: String,
    peer_feedback_enabled: bool,
    created_at: String,
    updated_at: String,
}

impl From<PerformanceConfigRecord> for ConfigPayload {
    fn from(record: PerformanceConfigRecord) -> Self {
        Self {
            id: record.id,
            owner_id: record.owner_id,
            business_id: record.business_id,
            rating_scale_type: record.rating_scale_type,
            rating_min: record.rating_min,
            rating_max: record.rating_max,
            rating_labels: record.rating_labels,
            peer_feedback_enabled: record.peer_feedback_enabled,
            created_at: format_rfc3339(record.created_at),
            updated_at: format_rfc3339(record.updated_at),
        }
    }
}

#[derive(Serialize)]
struct ConfigEnvelope {
    config: ConfigPayload,
}

#[derive(Serialize)]
struct CycleEnvelope {
    cycle: Option<Box<ReviewCyclePayload>>,
}

#[derive(Serialize)]
struct GoalEnvelope {
    goal: Option<Box<ReviewGoalPayload>>,
}

#[derive(Serialize)]
struct SuccessResponse {
    success: bool,
}

#[derive(Serialize)]
struct LegacyListReviewsResponse {
    reviews: Vec<PerformanceReviewPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

fn cycle_payload(record: ReviewCycleRecord) -> ReviewCyclePayload {
    ReviewCyclePayload {
        id: Some(record.id),
        owner_id: record.owner_id,
        name: record.name,
        r#type: record.cycle_type,
        period_start: record.period_start,
        period_end: record.period_end,
        status: record.status,
        created_at: unix_from_option(record.created_at),
        updated_at: unix_from_option(record.updated_at),
    }
}

fn review_payload(record: PerformanceReviewRecord) -> PerformanceReviewPayload {
    PerformanceReviewPayload {
        id: Some(record.id),
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        review_cycle_id: record.review_cycle_id,
        reviewer_employee_id: record.reviewer_employee_id,
        review_type: record.review_type,
        overall_rating: if record.overall_rating.is_empty() {
            None
        } else {
            Some(record.overall_rating)
        },
        narrative: if record.narrative.is_empty() {
            None
        } else {
            Some(record.narrative)
        },
        status: record.status,
        shared_with_employee_at: record
            .shared_with_employee_at
            .map(|time| time.and_utc().timestamp()),
        created_at: unix_from_option(record.created_at),
        updated_at: unix_from_option(record.updated_at),
    }
}

fn goal_payload(record: ReviewGoalRecord) -> ReviewGoalPayload {
    ReviewGoalPayload {
        id: record.id,
        owner_id: record.owner_id,
        employee_id: record.employee_id,
        review_cycle_id: record.review_cycle_id,
        title: record.title,
        description: record.description,
        weight: if record.weight == 0.0 {
            None
        } else {
            Some(record.weight)
        },
        success_criteria: if record.success_criteria.is_empty() {
            None
        } else {
            Some(record.success_criteria)
        },
        status: record.status,
        created_at: unix_from_option(record.created_at),
        updated_at: unix_from_option(record.updated_at),
    }
}

#[derive(Default, Deserialize)]
struct UpsertConfigBody {
    #[serde(default, deserialize_with = "null_default")]
    rating_scale_type: String,
    #[serde(default, deserialize_with = "null_default")]
    rating_min: i32,
    #[serde(default, deserialize_with = "null_default")]
    rating_max: i32,
    #[serde(default, deserialize_with = "null_default")]
    rating_labels: String,
    #[serde(default, deserialize_with = "null_default")]
    peer_feedback_enabled: bool,
}

async fn get_config(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let config = match service.get_performance_config(business_id).await {
        Ok(config) => config,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get performance config",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ConfigEnvelope {
            config: ConfigPayload::from(config),
        },
    )
}

async fn upsert_config(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpsertConfigBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !req.rating_scale_type.is_empty()
        && req.rating_scale_type != "numeric"
        && req.rating_scale_type != "descriptive"
    {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "rating_scale_type must be 'numeric' or 'descriptive'",
        );
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let config = match service
        .upsert_performance_config(
            business_id,
            UpsertConfigParams {
                rating_scale_type: req.rating_scale_type,
                rating_min: req.rating_min,
                rating_max: req.rating_max,
                rating_labels: req.rating_labels,
                peer_feedback_enabled: req.peer_feedback_enabled,
            },
        )
        .await
    {
        Ok(config) => config,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update performance config",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ConfigEnvelope {
            config: ConfigPayload::from(config),
        },
    )
}

async fn get_cycle(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match raw_id.parse::<i64>() {
        Ok(value) => value,
        Err(_) => return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid review cycle id"),
    };
    let cycle = match service.get_review_cycle(business_id, id).await {
        Ok(cycle) => cycle,
        Err(PerformanceError::ReviewCycleNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Review cycle not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get review cycle",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CycleEnvelope {
            cycle: Some(Box::new(cycle_payload(cycle))),
        },
    )
}

fn open_cycle_error(error: PerformanceError) -> Response {
    match error {
        PerformanceError::ReviewCycleNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Review cycle not found")
        }
        PerformanceError::CycleNotDraft => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Review cycle is not in draft status",
        ),
        _ => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to open review cycle",
        ),
    }
}

async fn open_cycle(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(_raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: OpenCycleBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.open_review_cycle(business_id, req.id).await {
        return open_cycle_error(error);
    }
    json_response(StatusCode::OK, &SuccessResponse { success: true })
}

#[derive(Default, Deserialize)]
struct OpenCycleBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
}

#[derive(Default, Deserialize)]
struct CreateGoalBody {
    #[serde(default, deserialize_with = "null_default")]
    employee_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    review_cycle_id: i64,
    #[serde(default, deserialize_with = "null_default")]
    title: String,
    #[serde(default, deserialize_with = "null_default")]
    description: String,
    #[serde(default, deserialize_with = "null_default")]
    weight: f64,
    #[serde(default, deserialize_with = "null_default")]
    success_criteria: String,
}

async fn create_goal(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateGoalBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.title.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "title is required");
    }
    if req.employee_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "employee_id is required");
    }
    if req.review_cycle_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "review_cycle_id is required");
    }
    if let Err(error) = crate::domain::validate_goal(&CreateGoalParams {
        employee_id: req.employee_id,
        review_cycle_id: req.review_cycle_id,
        title: req.title.clone(),
        weight: req.weight,
        ..Default::default()
    }) {
        return onekit_error_response(StatusCode::BAD_REQUEST, &error_text(&error));
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let goal = match service
        .create_goal(
            &auth_user,
            business_id,
            CreateGoalParams {
                employee_id: req.employee_id,
                review_cycle_id: req.review_cycle_id,
                title: req.title,
                description: req.description,
                weight: req.weight,
                success_criteria: req.success_criteria,
            },
        )
        .await
    {
        Ok(goal) => goal,
        Err(PerformanceError::ReviewCycleNotFound) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "review_cycle_id is invalid for this business",
            )
        }
        Err(PerformanceError::EmployeeNotFound) => {
            return onekit_error_response(
                StatusCode::NOT_FOUND,
                "Employee not found in this business",
            )
        }
        Err(PerformanceError::GoalSubjectNotAllowed) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error @ PerformanceError::NegativeGoalWeight)
        | Err(error @ PerformanceError::InvalidGoalWeight)
        | Err(error @ PerformanceError::EmptyGoalTitle) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error_text(&error))
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create goal",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GoalEnvelope {
            goal: Some(Box::new(goal_payload(goal))),
        },
    )
}

fn error_text(error: &PerformanceError) -> String {
    match error {
        PerformanceError::EmptyGoalTitle => "goal title is required".to_string(),
        PerformanceError::NegativeGoalWeight => "goal weight must be non-negative".to_string(),
        PerformanceError::InvalidGoalWeight => "goal weight must be between 0 and 100".to_string(),
        PerformanceError::EmptyCycleName => "review cycle name is required".to_string(),
        PerformanceError::InvalidCycleType => "invalid review cycle type".to_string(),
        PerformanceError::Other(message) => message.clone(),
        _ => "invalid request".to_string(),
    }
}

#[derive(Default, Deserialize)]
struct UpdateGoalBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
    #[serde(default, deserialize_with = "null_default")]
    title: String,
    #[serde(default, deserialize_with = "null_default")]
    description: String,
    #[serde(default, deserialize_with = "null_default")]
    weight: f64,
    #[serde(default, deserialize_with = "null_default")]
    success_criteria: String,
    #[serde(default, deserialize_with = "null_default")]
    status: String,
}

async fn update_goal(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(_raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateGoalBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.title.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "title is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service
        .update_goal(
            business_id,
            req.id,
            UpdateGoalParams {
                title: req.title,
                description: req.description,
                weight: req.weight,
                success_criteria: req.success_criteria,
                status: req.status,
            },
        )
        .await
    {
        return match error {
            PerformanceError::GoalNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Goal not found")
            }
            _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update goal"),
        };
    }
    json_response(StatusCode::OK, &SuccessResponse { success: true })
}

async fn list_reviews(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let cycle_id = match parse_query_i64(raw_query.as_deref(), "cycle_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match parse_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i32(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (reviews, total) = match service
        .list_reviews(business_id, cycle_id, employee_id, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list reviews",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &LegacyListReviewsResponse {
            reviews: reviews.into_iter().map(review_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

#[derive(Default, Deserialize)]
struct SubmitReviewBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
    #[serde(default, deserialize_with = "null_default")]
    rating: String,
    #[serde(default, deserialize_with = "null_default")]
    narrative: String,
}

fn submit_review_error(error: PerformanceError) -> Response {
    match error {
        PerformanceError::ReviewNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Review not found")
        }
        PerformanceError::ReviewAlreadySubmitted => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Review has already been submitted")
        }
        PerformanceError::InvalidRating => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Rating is invalid for the configured scale",
        ),
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to submit review"),
    }
}

async fn submit_review(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(_raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SubmitReviewBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.rating.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "rating is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service
        .submit_review(business_id, req.id, &req.rating, &req.narrative)
        .await
    {
        return submit_review_error(error);
    }
    json_response(StatusCode::OK, &SuccessResponse { success: true })
}

#[derive(Default, Deserialize)]
struct IdBody {
    #[serde(default, deserialize_with = "null_default")]
    id: i64,
}

async fn share_review(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(_raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: IdBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.share_review(business_id, req.id).await {
        return match error {
            PerformanceError::ReviewNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Review not found")
            }
            PerformanceError::ReviewNotSubmitted => onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Review must be submitted or completed before sharing",
            ),
            _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to share review"),
        };
    }
    json_response(StatusCode::OK, &SuccessResponse { success: true })
}

fn parse_pagination(raw_query: Option<&str>) -> Result<(i32, i32), Response> {
    let mut limit = 0i32;
    let mut offset = 0i32;
    if let Some(raw) = first_query_value(raw_query, "limit") {
        if !raw.is_empty() {
            limit = raw.parse::<i32>().map_err(|_| {
                onekit_error_response(StatusCode::BAD_REQUEST, "limit must be an integer")
            })?;
        }
    }
    if let Some(raw) = first_query_value(raw_query, "offset") {
        if !raw.is_empty() {
            offset = raw.parse::<i32>().map_err(|_| {
                onekit_error_response(StatusCode::BAD_REQUEST, "offset must be an integer")
            })?;
        }
    }
    if limit <= 0 {
        limit = 20;
    }
    if limit > 100 {
        limit = 100;
    }
    if offset < 0 {
        offset = 0;
    }
    Ok((limit, offset))
}

async fn list_review_cycles_v1(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let (limit, offset) = match parse_pagination(raw_query.as_deref()) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (cycles, total) = match service.list_review_cycles(business_id, limit, offset).await {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list review cycles",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListReviewCyclesResponse {
            cycles: cycles.into_iter().map(cycle_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

#[derive(Default, Deserialize)]
struct CreateCycleBody {
    #[serde(default, deserialize_with = "null_default")]
    name: String,
    #[serde(default, deserialize_with = "null_default", rename = "type")]
    cycle_type: String,
    #[serde(default, deserialize_with = "null_default")]
    period_start: String,
    #[serde(default, deserialize_with = "null_default")]
    period_end: String,
}

async fn create_review_cycle_v1(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateCycleBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.cycle_type.is_empty() {
        violations.push("type is required".to_string());
    }
    if req.period_start.is_empty() {
        violations.push("period_start is required".to_string());
    }
    if req.period_end.is_empty() {
        violations.push("period_end is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    if parse_date_strict(&req.period_start).is_none() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_start must be in YYYY-MM-DD format",
        );
    }
    if parse_date_strict(&req.period_end).is_none() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "period_end must be in YYYY-MM-DD format",
        );
    }
    if let (Some(start), Some(end)) = (
        parse_date_strict(&req.period_start),
        parse_date_strict(&req.period_end),
    ) {
        if end < start {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "period_end must not be before period_start",
            );
        }
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let cycle = match service
        .create_review_cycle(
            &auth_user,
            business_id,
            CreateReviewCycleParams {
                name: req.name,
                cycle_type: req.cycle_type,
                period_start: req.period_start,
                period_end: req.period_end,
            },
        )
        .await
    {
        Ok(cycle) => cycle,
        Err(PerformanceError::AccessDenied) => {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
        }
        Err(error @ PerformanceError::EmptyCycleName)
        | Err(error @ PerformanceError::InvalidCycleType) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, &error_text(&error))
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create review cycle",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateReviewCycleResponse {
            cycle: Some(Box::new(cycle_payload(cycle))),
        },
    )
}

#[derive(Default, Deserialize)]
struct OpenCycleV1Body {
    #[serde(default, rename = "cycle_id")]
    cycle_id: Option<String>,
}

async fn open_review_cycle_v1(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: OpenCycleV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let parsed_id = match req.cycle_id.as_deref() {
        None => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => Some(value),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let mut violations = Vec::new();
    match parsed_id {
        None => violations.push("cycle_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("cycle_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let cycle_id = parsed_id.unwrap_or_default();
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.open_review_cycle(business_id, cycle_id).await {
        return open_cycle_error(error);
    }
    json_response(StatusCode::OK, &OpenReviewCycleResponse { cycle: None })
}

async fn list_goals_v1(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let (limit, offset) = match parse_pagination(raw_query.as_deref()) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let employee_id = match parse_query_i64(raw_query.as_deref(), "employee_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let cycle_id = match parse_query_i64(raw_query.as_deref(), "review_cycle_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if employee_id < 0 || cycle_id < 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "filter ids must be positive when supplied",
        );
    }
    let (goals, total) = match service
        .list_goals(business_id, employee_id, cycle_id, limit, offset)
        .await
    {
        Ok(value) => value,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list goals")
        }
    };
    json_response(
        StatusCode::OK,
        &ListGoalsResponse {
            goals: goals.into_iter().map(goal_payload).collect(),
            total,
            limit,
            offset,
        },
    )
}

#[derive(Default, Deserialize)]
struct SubmitReviewV1Body {
    #[serde(default, rename = "review_id")]
    review_id: Option<String>,
    #[serde(default, deserialize_with = "null_default")]
    overall_rating: String,
    #[serde(default, deserialize_with = "null_default")]
    narrative: String,
}

async fn submit_review_v1(
    State(service): State<Arc<PerformanceService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SubmitReviewV1Body = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let parsed_id = match req.review_id.as_deref() {
        None => None,
        Some(raw) => match raw.parse::<i64>() {
            Ok(value) => Some(value),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let mut violations = Vec::new();
    match parsed_id {
        None => violations.push("review_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("review_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.overall_rating.is_empty() {
        violations.push("overall_rating is required".to_string());
    }
    if req.narrative.is_empty() {
        violations.push("narrative is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let review_id = parsed_id.unwrap_or_default();
    if req.overall_rating.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "rating is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_manage_permission(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service
        .submit_review(business_id, review_id, &req.overall_rating, &req.narrative)
        .await
    {
        return submit_review_error(error);
    }
    json_response(StatusCode::OK, &SubmitReviewResponse { review: None })
}
