use crate::{
    application::{scope, History},
    domain::Filter,
    infrastructure::took_too_long,
};
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{first_query_value, json_response, parse_query_i32, parse_query_i64, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::pos::audit::v1::types::ListAuditRequest;

pub fn router(history: History) -> Router {
    Router::new()
        .route("/pos/audit/v1/audit", get(list))
        .route("/pos/register-slip/v1/prints", post(crate::slip::record))
        .with_state(Arc::new(history))
}
/// Why a page could not be read. A search that ran out of time is the reader's to narrow. It is
/// no 504: the proxy in front of the API replaces that answer with a page of its own.
pub(crate) fn unread(error: &sqlx::Error) -> Response {
    if took_too_long(error) {
        return json_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &serde_json::json!({
                "code": "history_search_too_long",
                "message": "This search took too long. Try again or narrow it down.",
            }),
        );
    }
    ApiError::internal("Failed to list History").into_response()
}

pub(crate) async fn list(
    State(s): State<Arc<History>>,
    Extension(user): Extension<AuthUser>,
    RawQuery(query): RawQuery,
    request: Request,
) -> Result<Response, Response> {
    let raw = query.as_deref();
    let text = |key| first_query_value(raw, key).unwrap_or_default();
    let req = ListAuditRequest {
        from: text("from"),
        to: text("to"),
        location_id: parse_query_i64(raw, "location_id")?,
        terminal_id: parse_query_i64(raw, "terminal_id")?,
        employee_id: parse_query_i64(raw, "employee_id")?,
        group: text("group"),
        action: text("action"),
        entity_type: text("entity_type"),
        limit: parse_query_i32(raw, "limit")?,
        cursor: text("cursor"),
        min_amount: text("min_amount"),
        max_amount: text("max_amount"),
        currency: text("currency"),
        person: text("person"),
    };
    let mut checks = ContractChecks::default();
    checks.required("from", &req.from);
    checks.required("to", &req.to);
    checks.finish()?;
    let denied = || ApiError::permission_denied().into_response();
    let b = s
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| denied())?;
    let mut filter = Filter::parse(req).map_err(|e| ApiError::bad_request(e).into_response())?;
    let failed = |_| ApiError::internal("Failed to list History").into_response();
    let location = filter.req.location_id;
    if !s
        .logs
        .places(b, location, filter.req.terminal_id)
        .await
        .map_err(failed)?
    {
        return Err(ApiError::not_found("Location or register not found").into_response());
    }
    let actor =
        onion_pos_orders::api::till_actor(&s.orders, &s.gate, &user, b, location, request).await?;
    let visibility = scope(&actor, &mut filter).ok_or_else(denied)?;
    let page = s
        .logs
        .page(b, filter, &visibility)
        .await
        .map_err(|error| unread(&error))?;
    Ok(json_response(StatusCode::OK, &page))
}
