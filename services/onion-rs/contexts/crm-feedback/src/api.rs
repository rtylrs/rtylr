use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::crm::feedback::v1::types::{
    CreateFeedbackRequest, CreateFeedbackResponse, Feedback, ListFeedbackRequest,
    ListFeedbackResponse,
};

use crate::application::FeedbackService;
use crate::domain::{FeedbackInput, ListFilters};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<FeedbackService>) -> Router {
    Router::new()
        .route(
            "/crm/feedback/v1/feedback",
            get(list_feedback).post(create_feedback),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn parse_query_pairs(query: Option<&str>) -> std::collections::HashMap<String, String> {
    let mut values = std::collections::HashMap::new();
    if let Some(query) = query {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            values
                .entry(key.into_owned())
                .or_insert_with(|| value.into_owned());
        }
    }
    values
}

fn parse_i32_param(
    values: &std::collections::HashMap<String, String>,
    name: &str,
) -> Result<Option<i32>, Response> {
    match values.get(name) {
        None => Ok(None),
        Some(raw) => raw.parse::<i32>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                format!("invalid query parameter {name}: must be a 32-bit integer"),
            )
        }),
    }
}

async fn list_feedback(
    State(service): State<Arc<FeedbackService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    if auth_user.user_id == 0 || !auth_user.has_app_permission("crm", "crm:customers:view") {
        return permission_denied();
    }

    let values = parse_query_pairs(request.uri().query());
    let mut page = match parse_i32_param(&values, "page") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let mut page_size = match parse_i32_param(&values, "page_size") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let min_score = match parse_i32_param(&values, "min_score") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let max_score = match parse_i32_param(&values, "max_score") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let _ = ListFeedbackRequest::default();

    if page < 1 {
        page = 1;
    }
    if !(1..=100).contains(&page_size) {
        page_size = if page_size > 100 { 100 } else { 20 };
    }

    let filters = ListFilters {
        feedback_type: values.get("type").cloned().unwrap_or_default(),
        source: values.get("source").cloned().unwrap_or_default(),
        min_score: min_score.unwrap_or(0),
        max_score: max_score.unwrap_or(0),
        min_score_set: min_score.is_some(),
        max_score_set: max_score.is_some(),
    };

    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };

    let (items, total) = match service.list(business_id, &filters, page, page_size).await {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list feedback",
            )
        }
    };

    let feedback = items
        .into_iter()
        .map(|item| Feedback {
            id: item.id,
            owner_id: item.owner_id,
            customer_id: item.customer_id,
            r#type: item.feedback_type,
            score: item.score,
            comment: item.comment,
            source: item.source,
            created_at: item
                .created_at
                .map(|created| created.format("%Y-%m-%dT%H:%M:%SZ").to_string())
                .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
            customer_name: item.customer_name,
        })
        .collect();
    json_response(
        StatusCode::OK,
        &ListFeedbackResponse {
            feedback,
            total: total as i32,
            page,
            page_size,
        },
    )
}

async fn create_feedback(
    State(service): State<Arc<FeedbackService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let req: CreateFeedbackRequest = match trimmed {
        None => CreateFeedbackRequest::default(),
        Some(start) if &bytes[start..] == b"null" => CreateFeedbackRequest::default(),
        Some(_) => match serde_json::from_slice::<CreateFeedbackRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };

    if req.r#type.is_empty() {
        return validation_error_response(vec!["type is required".to_string()]);
    }
    if req.customer_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Customer ID is required");
    }
    if req.r#type.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Feedback type is required");
    }
    if req.r#type != "nps" && req.r#type != "review" {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Feedback type must be 'nps' or 'review'",
        );
    }
    if req.r#type == "nps" && !(0..=10).contains(&req.score) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "NPS score must be between 0 and 10",
        );
    }
    if req.r#type == "review" && !(1..=5).contains(&req.score) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Review score must be between 1 and 5",
        );
    }

    if auth_user.user_id == 0 || !auth_user.has_app_permission("crm", "crm:customers:edit") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    if !service
        .customer_exists_in_business(business_id, req.customer_id)
        .await
    {
        return onekit_error_response(StatusCode::NOT_FOUND, "Customer not found");
    }
    let id = match service
        .create(&FeedbackInput {
            owner_id: auth_user.user_id,
            business_id,
            customer_id: req.customer_id,
            feedback_type: req.r#type,
            score: req.score,
            comment: req.comment,
            source: req.source,
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create feedback",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateFeedbackResponse {
            feedback_id: id,
            message: "Feedback created successfully".to_string(),
        },
    )
}
