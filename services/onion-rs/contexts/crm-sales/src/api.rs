use crate::application::Sales;
use axum::extract::Path;
use axum::{extract::State, http::StatusCode, response::Response, routing::get, Extension, Router};
use onion_platform::http::ContractChecks;
use onion_platform::{
    auth::AuthUser,
    authorization::APP_CRM,
    http::{json_response, onekit_error_response},
};
use std::sync::Arc;
use voxie_contracts::contracts::crm::sales::v1::types::GetLeadResponse;
use voxie_contracts::contracts::crm::sales::v1::types::{ListRepsResponse, Rep};
pub fn router(sales: Arc<Sales>) -> Router {
    Router::new()
        .route("/crm/sales/v1/reps", get(reps))
        .route("/crm/sales/v1/leads/facets", get(facets))
        .route("/crm/sales/v1/leads/{id}", get(lead))
        .with_state(sales)
}
async fn caller(s: &Sales, u: &AuthUser, permission: &str) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, permission) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
async fn lead(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:view").await?;
    let value = s
        .repo
        .lead(b, id)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get lead")
        })?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Lead not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetLeadResponse {
            lead: Some(Box::new(value)),
        },
    ))
}
async fn facets(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
    let facets = s.repo.facets(b).await.map_err(|_| {
        onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list lead facets",
        )
    })?;
    Ok(json_response(StatusCode::OK, &facets))
}
async fn reps(
    State(s): State<Arc<Sales>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view").await?;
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
