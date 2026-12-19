use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::dashboard::v1::types as dto;

use crate::application::DashboardService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<DashboardService>) -> Router {
    Router::new()
        .route("/hub/dashboard/v1/kpis", get(get_kpis))
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

async fn get_kpis(
    State(service): State<Arc<DashboardService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id <= 0 || !auth_user.has_dashboard_permission("hub:dashboard:view") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(business_id) => business_id,
        Err(_) => return permission_denied(),
    };
    match service.get_kpis(business_id).await {
        Ok(kpi) => json_response(
            StatusCode::OK,
            &dto::GetKPIsResponse {
                revenue: kpi.revenue,
                order_count: kpi.order_count,
                staff_count: kpi.staff_count,
                customer_count: kpi.customer_count,
                low_stock_count: kpi.low_stock_count,
                active_apps: kpi.active_apps,
            },
        ),
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get KPIs"),
    }
}
