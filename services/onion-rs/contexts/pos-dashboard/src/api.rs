use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::pos::dashboard::v1::types::{DashboardRequest, DashboardResponse};

use crate::application::DashboardService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<DashboardService>) -> Router {
    Router::new()
        .route("/pos/dashboard/v1/dashboard", get(dashboard))
        .with_state(service)
}

async fn dashboard(
    State(service): State<Arc<DashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = DashboardRequest::default();
    if auth_user.user_id <= 0
        || !auth_user.has_app_permission(APP_POS, "pos:reports:view")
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
    match service.get_dashboard_stats(business_id).await {
        Ok(stats) => json_response(
            StatusCode::OK,
            &DashboardResponse {
                total_sales: stats.total_sales,
                order_count: stats.order_count as i32,
                avg_order: stats.avg_order,
                table_turnover: stats.table_turnover,
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get dashboard stats",
        ),
    }
}
