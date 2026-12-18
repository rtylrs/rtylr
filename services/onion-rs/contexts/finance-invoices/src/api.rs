use crate::{application::Invoices, domain::Page, wire::*};
use axum::{
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{
        first_query_value, json_response, onekit_error_response, parse_query_i64, ContractChecks,
    },
};
use std::sync::Arc;
pub fn router(s: Arc<Invoices>) -> Router {
    Router::new()
        .route("/finance/invoices/v1/invoices", get(list))
        .route("/finance/invoices/v1/invoices/billable-time", get(billable))
        .route("/finance/invoices/v1/invoices/{id}", get(detail))
        .with_state(s)
}
async fn viewer(s: &Invoices, u: &AuthUser) -> Result<i64, Response> {
    s.business(u, "finance:invoices:view").await.ok_or_else(|| {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    })
}
fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
fn page(q: Option<&str>) -> Result<Page, Response> {
    Ok(Page::new(
        parse_query_i64(q, "page")?,
        parse_query_i64(q, "page_size")?,
    ))
}
async fn list(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let value = |k| first_query_value(q, k).unwrap_or_default();
    let f = ListInvoicesRequest {
        status: value("status"),
        search: value("search"),
        customer_id: Some(parse_query_i64(q, "customer_id")?),
        project_id: Some(parse_query_i64(q, "project_id")?),
        date_from: value("date_from"),
        date_to: value("date_to"),
        page: parse_query_i64(q, "page")?,
        page_size: parse_query_i64(q, "page_size")?,
    };
    let b = viewer(&s, &u).await?;
    let result = s
        .store
        .list(b, f)
        .await
        .map_err(|_| failed("Failed to list invoices"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn billable(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let p = page(q.as_deref())?;
    let b = viewer(&s, &u).await?;
    let result = s
        .store
        .billable(b, p)
        .await
        .map_err(|_| failed("Failed to list billable time entries"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn detail(
    State(s): State<Arc<Invoices>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = viewer(&s, &u).await?;
    let result = s.store.detail(b, id).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Invoice not found")
        }
        _ => failed("Failed to get invoice"),
    })?;
    Ok(json_response(StatusCode::OK, &result))
}
