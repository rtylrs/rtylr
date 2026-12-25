use crate::application::History;
use axum::{
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Extension,
};
use chrono::{DateTime, Duration, SecondsFormat, Utc};
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{contract_body, json_response, ContractChecks},
};
use onion_pos_orders::application::resume::Change;
use std::sync::Arc;
use voxie_contracts::contracts::pos::register_slip::v1::types::{
    RecordSlipPrintRequest, RecordSlipPrintResponse,
};

pub const ACTION: &str = "print.register_slip.printed";

fn failed() -> Response {
    ApiError::internal("Failed to record the slip in History").into_response()
}

fn printed_at(raw: &str) -> Result<DateTime<Utc>, Response> {
    DateTime::parse_from_rfc3339(raw)
        .map(|at| at.with_timezone(&Utc))
        .map_err(|_| ApiError::bad_request("printed_at must be an RFC 3339 time").into_response())
}

/// Writes the "slip printed" History line of one Register entry. Only the
/// first print is written: a reprint finds the line and writes nothing.
pub(crate) async fn record(
    State(s): State<Arc<History>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: RecordSlipPrintRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("branch_id", r.branch_id);
    if r.client_entry_id.is_none() {
        checks.required("client_entry_id", "")
    }
    checks.length("client_entry_id", r.client_entry_id.as_deref(), 8, 64);
    if r.printed_at.is_none() {
        checks.required("printed_at", "")
    }
    checks.length("printed_at", r.printed_at.as_deref(), 1, 40);
    checks.length("operator_token", r.operator_token.as_deref(), 0, 4096);
    checks.finish()?;
    let at = printed_at(r.printed_at.as_deref().unwrap_or_default().trim())?;
    // A till clock a little ahead is fine; a print in the future is not.
    if at > Utc::now() + Duration::minutes(10) {
        return Err(ApiError::bad_request("printed_at is in the future").into_response());
    }
    let business = s
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    let location = r.branch_id.unwrap_or_default();
    let change = Change {
        business,
        user: &user,
        id: 0,
        edit: (),
        gate: &s.gate,
        token: r.operator_token.as_deref().unwrap_or_default().trim(),
    };
    // The print time, not now: a print sent later from the queue keeps the
    // PIN sign-in it was made under.
    let actor =
        onion_pos_orders::api::register_actor(&s.orders, change, location, Some(at)).await?;
    let key = r.client_entry_id.as_deref().unwrap_or_default();
    let (entry_id, early) = s
        .logs
        .slip_entry(business, location, key, at)
        .await
        .map_err(|_| failed())?
        .ok_or_else(|| ApiError::not_found("Register entry not found").into_response())?;
    if early {
        return Err(
            ApiError::bad_request("printed_at is before the entry was made").into_response(),
        );
    }
    let recorded = s
        .logs
        .slip_printed(
            business,
            entry_id,
            (actor.employee, actor.roster, user.user_id),
            &at.to_rfc3339_opts(SecondsFormat::Secs, true),
        )
        .await
        .map_err(|_| failed())?;
    Ok(json_response(
        StatusCode::OK,
        &RecordSlipPrintResponse { recorded, entry_id },
    ))
}
