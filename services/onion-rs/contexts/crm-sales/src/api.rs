use crate::application::Sales;
use axum::{extract::State, http::StatusCode, response::Response, routing::get, Extension, Router};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_CRM,
    http::{json_response, onekit_error_response},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::{ListRepsResponse, Rep};
pub fn router(sales: Arc<Sales>) -> Router {
    Router::new()
        .route("/crm/sales/v1/reps", get(reps))
        .with_state(sales)
}
async fn reps(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, "crm:customers:view") {
        return Err(denied());
    }
    let b = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())?;
    let reps = s
        .repo
        .reps(b)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list reps")
        })?
        .into_iter()
        .map(|(id, name)| Rep { id, name })
        .collect();
    Ok(json_response(StatusCode::OK, &ListRepsResponse { reps }))
}
