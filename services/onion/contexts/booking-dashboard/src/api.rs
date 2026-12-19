use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::booking::dashboard::v1::types::GetDashboardResponse;

use crate::application::BookingDashboardService;

pub fn router(service: Arc<BookingDashboardService>) -> Router {
    Router::new()
        .route("/booking/dashboard/v1/dashboard", get(get_dashboard))
        .with_state(service)
}

async fn get_dashboard(
    State(service): State<Arc<BookingDashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id == 0 {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::FORBIDDEN,
                "You don't have permission to access this resource",
            )
        }
    };
    let data = match service.get_dashboard(business_id).await {
        Ok(data) => data,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get dashboard",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetDashboardResponse {
            today_count: data.today_count as i32,
            upcoming_count: data.upcoming_count as i32,
            cancellation_rate: data.cancellation_rate,
            revenue: data.revenue,
        },
    )
}
