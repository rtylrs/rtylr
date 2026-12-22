use super::*;
use axum::extract::RawQuery;
use onion_platform::http::{first_query_value, parse_query_i64};
use onion_platform::{auth::has_scoped_app_permission, authorization::APP_POS};
use voxie_contracts::contracts::pos::cash::v1::types::{
    CashAdjustRequest, CashAdjustResponse, CashDropRequest, CashDropResponse, CashPickupRequest,
    CashPickupResponse, ListCashMovementsResponse, ListSafeBalancesResponse, SafeBalance,
};

fn denied() -> Response {
    ApiError::permission_denied().into_response()
}
fn query(raw: Option<&str>, key: &str) -> Result<i64, Response> {
    let id = parse_query_i64(raw, key)?;
    let mut checks = ContractChecks::default();
    checks.required_positive(key, first_query_value(raw, key).map(|_| id));
    checks.finish()?;
    Ok(id)
}
pub(super) async fn safe(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let loc = query(raw.as_deref(), "location_id")?;
    if !has_scoped_app_permission(
        &u,
        APP_POS,
        "pos:cash:view",
        "pos_location",
        &loc.to_string(),
    ) {
        return Err(denied());
    }
    let b = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|error| {
            eprintln!("Failed to resolve business for safe location {loc}: {error}");
            denied()
        })?;
    let failed = |error: String| {
        eprintln!("Failed to list safe balances for business {b} location {loc}: {error}");
        ApiError::internal("Failed to list safe balances").into_response()
    };
    if !s
        .safe_locations
        .location_belongs_to_business(b, loc)
        .await
        .map_err(failed)?
    {
        return Err(ApiError::not_found("Location not found").into_response());
    }
    let rows = infrastructure::balances(&s.ledger.0, b, loc)
        .await
        .map_err(|error| failed(format!("{error:?}")))?;
    let balances = rows
        .into_iter()
        .map(|(currency, value)| SafeBalance {
            currency,
            amount: value.float64(),
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ListSafeBalancesResponse { balances },
    ))
}
// Database messages and decode sources can include customer values.
pub(super) fn movement_error_detail(error: &sqlx::Error) -> String {
    use sqlx::Error;
    match error {
        Error::Database(db) => {
            let number = db
                .try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
                .map(|e| e.number());
            format!("database code={:?} number={number:?}", db.code())
        }
        Error::ColumnDecode { index, .. } => format!("cannot decode column {index}"),
        Error::ColumnNotFound(_)
        | Error::PoolClosed
        | Error::PoolTimedOut
        | Error::WorkerCrashed => error.to_string(),
        Error::Io(io) => format!("I/O error: {}", io.kind()),
        Error::Tls(_) => "TLS failure".into(),
        Error::Protocol(_) => "protocol failure".into(),
        Error::Decode(_) => "decode failure".into(),
        _ => "unexpected database failure".into(),
    }
}

pub(super) async fn movements(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let session = query(raw.as_deref(), "session_id")?;
    let scope = application::movement_scope(&u).ok_or_else(denied)?;
    let b = s
        .cash_business(&u, application::CASH_VIEW)
        .await
        .ok_or_else(denied)?;
    let mut movements = infrastructure::list(&s.ledger.0, b, session, scope)
        .await
        .map_err(|error| {
            eprintln!(
                "list cash movements business={b} session={session}: {}",
                movement_error_detail(&error)
            );
            ApiError::internal("Failed to list cash movements").into_response()
        })?;
    for movement in &mut movements {
        s.sign(movement).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &ListCashMovementsResponse { movements },
    ))
}

macro_rules! cash_action {
    ($handler:ident,$request:ty,$response:ident,$kind:literal,$permissions:expr,$label:literal,$error:literal) => {
        pub(super) async fn $handler(
            State(s): State<Arc<Register>>,
            Extension(u): Extension<AuthUser>,
            request: Request,
        ) -> Result<Response, Response> {
            let r: $request = contract_body(request).await?;
            let mut checks = ContractChecks::default();
            checks.required_positive("branch_id", r.branch_id);
            checks.required_positive("terminal_id", r.terminal_id);
            checks.required_positive("session_id", r.session_id);
            checks.required_positive("employee_id", r.employee_id);
            checks.required_positive_amount("amount", r.amount);
            checks.required("reason", &r.reason);
            checks.finish()?;
            let branch = r.branch_id.ok_or_else(denied)?;
            let policy = application::legacy_access(&u, branch, $permissions).ok_or_else(denied)?;
            let b = s.tenant.resolve_business_id(u.business_id, u.user_id).await.map_err(|error| {
                eprintln!("Failed to resolve business for cash action at branch {branch}: {error}");
                denied()
            })?;
            if $kind == "cash_in" && r.reason.trim().is_empty() {
                return Err(
                    ApiError::bad_request("reason is required for adjustments").into_response()
                );
            }
            let amount =
                CurrencyAmount::from_float64(r.amount.unwrap_or_default()).map_err(|_| {
                    ApiError::bad_request("Amount must have at most three decimal places")
                        .into_response()
                })?;
            let input = Input {
                branch_id: r.branch_id,
                terminal_id: r.terminal_id,
                session_id: r.session_id,
                r#type: Some($kind.into()),
                reason: Some(r.reason),
                ..Default::default()
            };
            let movement_id = s
                .legacy(b, u.user_id, input, amount, policy)
                .await
                .map_err(|e| match e {
                    Failure::Storage => {
                        eprintln!("{} for business {b} at branch {branch}", $error);
                        ApiError::internal($error).into_response()
                    }
                    other => failure(other),
                })?;
            Ok(json_response(
                StatusCode::OK,
                &$response {
                    movement_id,
                    message: $label.into(),
                },
            ))
        }
    };
}
cash_action!(
    drop_cash,
    CashDropRequest,
    CashDropResponse,
    "drop",
    &["pos:cash:drop"],
    "Cash drop recorded successfully",
    "Failed to create cash drop"
);
cash_action!(
    pickup,
    CashPickupRequest,
    CashPickupResponse,
    "cash_out",
    &["pos:cash:pickup"],
    "Cash pickup recorded successfully",
    "Failed to create cash pickup"
);
cash_action!(
    adjust,
    CashAdjustRequest,
    CashAdjustResponse,
    "cash_in",
    &["pos:cash:approve", application::CASH_VIEW],
    "Cash adjustment recorded successfully",
    "Failed to create cash adjustment"
);

pub(super) async fn link_legacy(
    State(service): State<Arc<Register>>,
    Extension(device): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let mut input: LinkLegacyCashMovementRequest = contract_body(request).await?;
    let business = service
        .tenant
        .resolve_business_id(device.business_id, device.user_id)
        .await
        .map_err(|_| {
            eprintln!(
                "Failed to resolve cash link business for device {}",
                device.user_id
            );
            denied()
        })?;
    if business <= 0 || input.business_id != Some(business) || device.user_id <= 0 {
        return Err(denied());
    }
    let token = std::mem::take(&mut input.operator_token);
    let link = domain::LegacyLink::parse(input).ok_or_else(|| failure(Failure::Invalid))?;
    let manager = service
        .cash_manager(&device, business, link.branch, &token)
        .await
        .map_err(|reason| {
            eprintln!(
                "Cash link manager verification failed for business {business} at branch {}: {reason:?}",
                link.branch
            );
            match reason {
                onion_pos_orders::domain::resume::Refusal::Unavailable => ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Manager verification unavailable",
                )
                .into_response(),
                _ => denied(),
            }
        })?;
    let duplicate =
        infrastructure::link_legacy(&service.ledger.0, business, device.user_id, &manager, &link)
            .await
            .map_err(|error| {
                eprintln!(
                    "Failed to verify legacy cash link for business {business}: {}",
                    movement_error_detail(&error)
                );
                ApiError::internal("Failed to verify cash posting").into_response()
            })?
            .ok_or_else(|| {
                ApiError::new(StatusCode::CONFLICT, "Cash posting could not be verified")
                    .into_response()
            })?;
    Ok(json_response(
        StatusCode::OK,
        &LinkLegacyCashMovementResponse {
            queue_id: link.queue,
            movement_id: link.movement,
            duplicate,
        },
    ))
}

#[cfg(test)]
mod safe_tests;

#[cfg(test)]
mod legacy_tests;

#[cfg(test)]
mod legacy_link_tests;
