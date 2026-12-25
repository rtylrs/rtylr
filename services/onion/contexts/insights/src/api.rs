use crate::{application::Insights, domain::period};
use axum::{
    extract::{RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{first_query_value, json_response, onekit_error_response},
};
use std::sync::Arc;
mod customer;
mod dashboard;
mod operations;
mod products;
mod register;
pub(crate) mod reports;
pub(crate) mod revenue;
use voxie_contracts::contracts::insights::setting::v1::types::*;
pub fn router(s: Arc<Insights>) -> Router {
    Router::new()
        .route("/insights/dashboard/v1/projects", get(dashboard::projects))
        .route(
            "/insights/dashboard/v1/projects/{project_id}",
            get(dashboard::project),
        )
        .route("/insights/dashboard/v1/summary", get(dashboard::summary))
        .route("/insights/dashboard/v1/sales", get(dashboard::sales))
        .route("/insights/dashboard/v1/insights", get(dashboard::delivery))
        .route("/insights/dashboard/v1/roadmap", get(dashboard::roadmap))
        .route("/insights/dashboard/v1/workload", get(dashboard::workload))
        .route("/insights/dashboard/v1/hours", get(dashboard::hours))
        .route("/insights/register/v1/locations", get(register::locations))
        .route("/insights/register/v1/cash-out", get(register::cash_out))
        .route("/insights/register/v1/waste-cost", get(register::waste))
        .route(
            "/insights/register/v1/drawer-differences",
            get(register::drawers),
        )
        .route(
            "/insights/report/v1/templates",
            get(reports::templates).post(reports::create_template),
        )
        .route("/insights/report/v1/templates/{id}", get(reports::template))
        .route(
            "/insights/report/v1/scheduled",
            get(reports::list).post(reports::create),
        )
        .route(
            "/insights/report/v1/scheduled/{id}",
            axum::routing::put(reports::update).delete(reports::delete),
        )
        .route(
            "/insights/report/v1/reports/revenue/export",
            get(reports::export),
        )
        .route(
            "/insights/report/v1/reports/revenue/generate",
            axum::routing::post(reports::generate),
        )
        .route(
            "/insights/product/v1/performance",
            get(products::performance),
        )
        .route("/insights/product/v1/best-sellers", get(products::best))
        .route("/insights/product/v1/categories", get(products::categories))
        .route("/insights/product/v1/slow-movers", get(products::slow))
        .route("/insights/product/v1/margins", get(products::margins))
        .route("/insights/operation/v1/summary", get(operations::summary))
        .route("/insights/operation/v1/shifts", get(operations::shifts))
        .route(
            "/insights/operation/v1/headcount",
            get(operations::headcount),
        )
        .route("/insights/operation/v1/time-off", get(operations::leave))
        .route(
            "/insights/operation/v1/utilization",
            get(operations::utilization),
        )
        .route("/insights/revenue/v1/overview", get(revenue::overview))
        .route("/insights/revenue/v1/by-app", get(revenue::apps))
        .route("/insights/revenue/v1/comparison", get(revenue::compare))
        .route(
            "/insights/setting/v1/settings",
            get(settings).put(update_settings),
        )
        .route(
            "/insights/customer/v1/analytics",
            get(customer::cohort::<false>),
        )
        .route("/insights/customer/v1/churn", get(customer::cohort::<true>))
        .route("/insights/customer/v1/ltv", get(customer::ltv))
        .route("/insights/customer/v1/top", get(customer::top))
        .route("/insights/financial/v1/cash-flow", get(series::<true>))
        .route("/insights/financial/v1/expenses", get(series::<false>))
        .route("/insights/financial/v1/invoice-aging", get(aging))
        .with_state(s)
}
async fn business(s: &Insights, u: &AuthUser, key: &str) -> Result<i64, Response> {
    s.business(u, key).await.ok_or_else(|| {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    })
}
async fn today(s: &Insights, b: i64) -> Result<chrono::NaiveDate, Response> {
    s.store
        .today(b)
        .await
        .map_err(|_| failure("Failed to load the business calendar"))
}
async fn settings(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, "insights:dashboard:view").await?;
    let settings = s
        .store
        .settings(b)
        .await
        .map_err(|_| failure("Failed to load insights settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetInsightsSettingsResponse {
            settings: Some(Box::new(settings)),
        },
    ))
}
async fn update_settings(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Result<Response, Response> {
    let f: UpdateInsightsSettingsRequest = onion_platform::http::contract_body(req).await?;
    let mut settings = f.settings.ok_or_else(|| {
        onion_platform::http::validation_error_response(vec!["settings is required".into()])
    })?;
    let b = business(&s, &u, "insights:settings:edit").await?;
    let locale = s
        .store
        .locale(b)
        .await
        .map_err(|_| failure("Failed to save insights settings"))?;
    crate::domain::settings_defaults(&mut settings, &locale.currency);
    crate::domain::validate_settings(&settings)
        .map_err(|m| onekit_error_response(StatusCode::BAD_REQUEST, m))?;
    s.store
        .save_settings(b, &settings)
        .await
        .map_err(|_| failure("Failed to save insights settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateInsightsSettingsResponse {
            settings: Some(settings),
        },
    ))
}
fn failure(m: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, m)
}
/// Answers as `failure` does and leaves the reason in the server log.
fn unreadable(m: &str, error: sqlx::Error) -> Response {
    eprintln!("insights: {m}: {error}");
    failure(m)
}
async fn aging(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, "insights:financial:view").await?;
    let result = s
        .store
        .aging(b)
        .await
        .map_err(|_| failure("Failed to load invoice aging"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn series<const CASH: bool>(
    State(s): State<Arc<Insights>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, "insights:financial:view").await?;
    let raw = first_query_value(q.as_deref(), "period").unwrap_or_default();
    let r = period(&raw, today(&s, b).await?, CASH)
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid period"))?;
    if CASH {
        let result = s
            .store
            .flow(b, r)
            .await
            .map_err(|e| unreadable("Failed to load cash flow analytics", e))?;
        Ok(json_response(StatusCode::OK, &result))
    } else {
        let result = s
            .store
            .expenses(b, r)
            .await
            .map_err(|e| unreadable("Failed to load expense analytics", e))?;
        Ok(json_response(StatusCode::OK, &result))
    }
}
