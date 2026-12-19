use crate::{application::Statements, domain::Error};
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Extension, Router,
};
use chrono::NaiveDate;
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{first_query_value, json_response, parse_query_i64, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::pos::customer_statement::v1::types::GetCustomerStatementRequest;

pub fn router(service: Statements) -> Router {
    Router::new()
        .route("/pos/customer-statement/v1/statement", get(statement))
        .with_state(Arc::new(service))
}
fn failure(e: Error) -> Response {
    match e {
        Error::Period => ApiError::bad_request(
            "The period must start before it ends, and end before the year 9000",
        ),
        Error::Missing => ApiError::not_found("Customer not found"),
        Error::TooLong => ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Too many lines for one statement: choose a shorter period",
        ),
        Error::Mismatch => ApiError::new(
            StatusCode::CONFLICT,
            "This statement does not match Finance. Check the customer's invoices in Finance.",
        ),
        Error::Storage => ApiError::internal("Failed to read the statement"),
    }
    .into_response()
}
async fn statement(
    State(s): State<Arc<Statements>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
    request: Request,
) -> Result<Response, Response> {
    let raw = raw.as_deref();
    let r = GetCustomerStatementRequest {
        location_id: parse_query_i64(raw, "location_id")?,
        customer_id: parse_query_i64(raw, "customer_id")?,
        from: first_query_value(raw, "from").unwrap_or_default(),
        to: first_query_value(raw, "to"),
    };
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", Some(r.location_id));
    checks.required_positive("customer_id", Some(r.customer_id));
    checks.required("from", &r.from);
    checks.finish()?;
    let b = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    onion_pos_orders::api::register_access(&s.orders, &s.gate, &u, b, r.location_id, request)
        .await?;
    let date = |v: &str| {
        NaiveDate::parse_from_str(v, "%Y-%m-%d")
            .ok()
            .filter(|d| d.to_string() == v)
    };
    let from = date(&r.from).ok_or_else(|| {
        ApiError::bad_request("from must be a date such as 2026-12-01").into_response()
    })?;
    let to =
        r.to.filter(|v| !v.is_empty())
            .map(|v| {
                date(&v).ok_or_else(|| {
                    ApiError::bad_request("to must be a date such as 2026-12-31").into_response()
                })
            })
            .transpose()?;
    let page = s.read(b, r.customer_id, from, to).await.map_err(failure)?;
    Ok(json_response(StatusCode::OK, &page))
}
