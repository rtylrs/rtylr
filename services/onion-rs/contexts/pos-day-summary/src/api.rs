use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::pos::day_summary::v1::types::{
    DaySummaryRequest, DaySummaryResponse,
};

use crate::application::DaySummaryService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<DaySummaryService>) -> Router {
    Router::new()
        .route("/pos/day-summary/v1/day-summary", get(day_summary))
        .with_state(service)
}

fn matches_date_shape(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[8..10].iter().all(u8::is_ascii_digit)
}

async fn day_summary(
    State(service): State<Arc<DaySummaryService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let req = DaySummaryRequest {
        date: first_query_value(raw_query.as_deref(), "date").unwrap_or_default(),
    };
    if req.date.is_empty() {
        return validation_error_response(vec!["date is required".to_string()]);
    }
    if !matches_date_shape(&req.date) {
        return onekit_error_response(StatusCode::BAD_REQUEST, "date must be in YYYY-MM-DD format");
    }
    if !auth_user.has_app_permission(APP_POS, "pos:reports:view")
        || !auth_user.has_any_app_scope(APP_POS)
    {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
    };
    let summary = match service.get_day_summary(business_id, &req.date).await {
        Ok(summary) => summary,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get day summary",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &DaySummaryResponse {
            total_sales: summary.total_sales,
            total_tax: summary.total_tax,
            total_tips: summary.total_tips,
            total_refunds: summary.total_refunds,
            total_orders: summary.total_orders,
            payment_breakdown: summary.payment_breakdown,
        },
    )
}
