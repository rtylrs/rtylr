use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::review::v1::types::{
    CreateReviewRequest, CreateReviewResponse, ListReviewsRequest, ListReviewsResponse, Review,
};

use crate::application::ReviewsService;
use crate::domain::{normalize_status, validate_ratings, ReviewError, ReviewInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<ReviewsService>) -> Router {
    Router::new()
        .route(
            "/hr/review/v1/reviews",
            get(list_reviews).post(create_review),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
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

async fn resolve_business(service: &ReviewsService, auth_user: &AuthUser) -> Result<i64, Response> {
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

async fn list_reviews(
    State(service): State<Arc<ReviewsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListReviewsRequest::default();
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list reviews",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListReviewsResponse {
            reviews: items
                .into_iter()
                .map(|item| Review {
                    id: item.id,
                    owner_id: item.owner_id,
                    staff_id: item.staff_id,
                    reviewer_id: item.reviewer_id,
                    period: item.period,
                    rating: item.rating,
                    goals_rating: item.goals_rating,
                    values_rating: item.values_rating,
                    skills_rating: item.skills_rating,
                    notes: item.notes,
                    status: item.status,
                    created_at: format_time(item.created_at),
                    updated_at: format_time(item.updated_at),
                })
                .collect(),
        },
    )
}

async fn create_review(
    State(service): State<Arc<ReviewsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateReviewRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.staff_id.is_none() {
        violations.push("staff_id is required".to_string());
    }
    if req.period.is_empty() {
        violations.push("period is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let staff_id = req.staff_id.unwrap_or(0);
    if staff_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "staffId is required");
    }
    if req.period.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "period is required");
    }
    let status = match normalize_status(&req.status) {
        Ok(status) => status,
        Err(_) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "status must be draft, submitted or acknowledged",
            )
        }
    };
    if !validate_ratings([
        req.rating,
        req.goals_rating,
        req.values_rating,
        req.skills_rating,
    ]) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ratings must be between 0 and 5");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &ReviewInput {
                staff_id,
                reviewer_id: req.reviewer_id,
                period: req.period,
                rating: req.rating,
                goals_rating: req.goals_rating,
                values_rating: req.values_rating,
                skills_rating: req.skills_rating,
                notes: req.notes,
                status,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(ReviewError::StaffNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Staff member not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create review",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateReviewResponse {
            id,
            message: "Review created successfully".to_string(),
        },
    )
}
