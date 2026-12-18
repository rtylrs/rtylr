use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hr::training::v1::types::{
    CreateTrainingCourseRequest, CreateTrainingCourseResponse, ListTrainingCoursesRequest,
    ListTrainingCoursesResponse, TrainingCourse,
};

use crate::application::TrainingService;
use crate::domain::TrainingCourseInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<TrainingService>) -> Router {
    Router::new()
        .route(
            "/hr/training/v1/courses",
            get(list_training_courses).post(create_training_course),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn course_payload(course: crate::domain::TrainingCourse) -> TrainingCourse {
    TrainingCourse {
        id: course.id,
        owner_id: course.owner_id,
        name: course.name,
        description: course.description,
        duration_hours: course.duration_hours,
        is_required: course.is_required,
        created_at: format_time(course.created_at),
    }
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

async fn resolve_business(
    service: &TrainingService,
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

async fn list_training_courses(
    State(service): State<Arc<TrainingService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListTrainingCoursesRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list training courses",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTrainingCoursesResponse {
            courses: items.into_iter().map(course_payload).collect(),
        },
    )
}

async fn create_training_course(
    State(service): State<Arc<TrainingService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTrainingCourseRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    if req.name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "name is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &TrainingCourseInput {
                name: req.name,
                description: req.description,
                duration_hours: req.duration_hours,
                is_required: req.is_required,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create training course",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateTrainingCourseResponse {
            id,
            message: "Training course created successfully".to_string(),
        },
    )
}
