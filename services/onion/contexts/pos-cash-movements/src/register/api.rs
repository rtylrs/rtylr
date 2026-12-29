use super::*;
use axum::extract::RawQuery;
use onion_platform::http::{first_query_value, parse_query_i64};
use onion_platform::{auth::has_scoped_app_permission, authorization::APP_POS};
use onion_pos_orders::application::resume::Actor;
use voxie_contracts::contracts::pos::cash::v1::types::{
    CashAdjustRequest, CashAdjustResponse, CashDropRequest, CashDropResponse, CashPickupRequest,
    CashPickupResponse, ListCashMovementsResponse, ListSafeBalancesResponse,
    ReviewLegacyCashLinkRequest, ReviewLegacyCashLinkResponse, SafeBalance,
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
        .map_err(|error| failed(movement_error_detail(&error)))?;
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

/// Drops and pickups go by the account the till is signed in with.
async fn by_account(
    service: &Register,
    user: &AuthUser,
    branch: i64,
    permission: &str,
) -> Result<application::Acting, Response> {
    let policy = application::legacy_access(user, branch, &[permission]).ok_or_else(denied)?;
    let business = service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|error| {
            eprintln!("Failed to resolve business for cash action at branch {branch}: {error}");
            denied()
        })?;
    Ok(application::Acting {
        business,
        actor: Actor {
            employee: user.user_id,
            roster: None,
        },
        approved_by: None,
        policy,
    })
}

/// An adjustment is approved by a manager with their own PIN at the location.
/// The till's account only says which till it is.
async fn by_manager(
    service: &Register,
    device: &AuthUser,
    branch: i64,
    token: &str,
) -> Result<application::Acting, Response> {
    if token.trim().is_empty() {
        return Err(ApiError::bad_request("A PIN sign-in is required").into_response());
    }
    let business = till_business(service, device, branch).await?;
    let (actor, policy) = manager_at(service, device, business, branch, token).await?;
    Ok(application::Acting {
        business,
        approved_by: Some(actor.employee),
        actor,
        policy,
    })
}

// Without a permission for the till's account, a manager's PIN is needed.
macro_rules! cash_action {
    ($handler:ident,$request:ty,$response:ident,$kind:literal,$permission:expr,$label:literal,$error:literal) => {
        pub(super) async fn $handler(
            State(s): State<Arc<Register>>,
            Extension(u): Extension<AuthUser>,
            request: Request,
        ) -> Result<Response, Response> {
            let token = request
                .headers()
                .get(onion_platform::posoperator::HEADER)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_owned();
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
            let acting = match $permission {
                Some(permission) => by_account(&s, &u, branch, permission).await?,
                None => by_manager(&s, &u, branch, &token).await?,
            };
            let b = acting.business;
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
            let movement_id =
                s.legacy(u.user_id, input, amount, acting)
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
    Some("pos:cash:drop"),
    "Cash drop recorded successfully",
    "Failed to create cash drop"
);
cash_action!(
    pickup,
    CashPickupRequest,
    CashPickupResponse,
    "cash_out",
    Some("pos:cash:pickup"),
    "Cash pickup recorded successfully",
    "Failed to create cash pickup"
);
cash_action!(
    adjust,
    CashAdjustRequest,
    CashAdjustResponse,
    "cash_in",
    None::<&str>,
    "Cash adjustment recorded successfully",
    "Failed to create cash adjustment"
);

async fn authorize_legacy(
    service: &Register,
    device: &AuthUser,
    expected_business: Option<i64>,
    branch: i64,
    token: &str,
) -> Result<(i64, Actor, application::SessionLocation), Response> {
    if expected_business.is_none_or(|id| id <= 0) {
        return Err(failure(Failure::Invalid));
    }
    let business = till_business(service, device, branch).await?;
    if expected_business != Some(business) {
        return Err(denied());
    }
    let (manager, policy) = manager_at(service, device, business, branch, token).await?;
    Ok((business, manager, policy))
}

/// The business of a till signed in at the location.
async fn till_business(
    service: &Register,
    device: &AuthUser,
    branch: i64,
) -> Result<i64, Response> {
    let business = service
        .tenant
        .resolve_business_id(device.business_id, device.user_id)
        .await
        .map_err(|error| {
            eprintln!(
                "Failed to resolve the business of till account {}: {error}",
                device.user_id
            );
            denied()
        })?;
    if business <= 0
        || device.user_id <= 0
        || !has_scoped_app_permission(
            device,
            APP_POS,
            "pos:orders:view",
            "pos_location",
            &branch.to_string(),
        )
    {
        return Err(denied());
    }
    Ok(business)
}

/// The manager behind the PIN, who may approve cash at the location now.
async fn manager_at(
    service: &Register,
    device: &AuthUser,
    business: i64,
    branch: i64,
    token: &str,
) -> Result<(Actor, application::SessionLocation), Response> {
    service
        .cash_manager(device, business, branch, token)
        .await
        .map_err(|reason| {
            eprintln!(
                "Cash manager verification failed for business {business} at branch {branch}: {reason:?}"
            );
            match reason {
                onion_pos_orders::domain::resume::Refusal::Unavailable => ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Manager verification unavailable",
                )
                .into_response(),
                onion_pos_orders::domain::resume::Refusal::Unchecked => {
                    ApiError::internal("Could not check the PIN sign-in").into_response()
                }
                _ => denied(),
            }
        })
}

pub(super) async fn review_legacy(
    State(service): State<Arc<Register>>,
    Extension(device): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let input: ReviewLegacyCashLinkRequest = contract_body(request).await?;
    let till = domain::LegacyTill::parse(input.branch_id, input.session_id, input.terminal_id)
        .ok_or_else(|| failure(Failure::Invalid))?;
    let (business, manager, policy) = authorize_legacy(
        &service,
        &device,
        input.business_id,
        till.branch,
        &input.operator_token,
    )
    .await?;
    let manager_pos_user_id = manager.roster.ok_or_else(denied)?;
    if !infrastructure::review_till(&service.ledger.0, business, device.user_id, &till, policy)
        .await
        .map_err(|error| {
            eprintln!(
                "Failed to review cash link for business {business}: {}",
                movement_error_detail(&error)
            );
            ApiError::internal("Failed to verify cash link access").into_response()
        })?
    {
        return Err(denied());
    }
    let response = json_response(
        StatusCode::OK,
        &ReviewLegacyCashLinkResponse {
            business_id: business,
            branch_id: till.branch,
            session_id: till.session,
            terminal_id: till.terminal,
            device_user_id: device.user_id,
            manager_user_id: manager.employee,
            manager_pos_user_id,
        },
    );
    Ok(no_store(response))
}

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

pub(super) async fn link_legacy(
    State(service): State<Arc<Register>>,
    Extension(device): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    cash_link(&service, &device, request, LinkAction::Link).await
}

pub(super) async fn confirm_legacy(
    State(service): State<Arc<Register>>,
    Extension(device): Extension<AuthUser>,
    request: Request,
) -> Response {
    let result = cash_link(&service, &device, request, LinkAction::Confirm).await;
    no_store(result.unwrap_or_else(|error| error))
}

enum LinkAction {
    Link,
    Confirm,
}

async fn cash_link(
    service: &Register,
    device: &AuthUser,
    request: Request,
    action: LinkAction,
) -> Result<Response, Response> {
    let mut input: LinkLegacyCashMovementRequest = contract_body(request).await?;
    let expected_business = input.business_id;
    let token = std::mem::take(&mut input.operator_token);
    let link = domain::LegacyLink::parse(input).ok_or_else(|| failure(Failure::Invalid))?;
    let (business, manager, policy) =
        authorize_legacy(service, device, expected_business, link.till.branch, &token).await?;
    let pool = &service.ledger.0;
    let duplicate = match action {
        LinkAction::Link => {
            infrastructure::link_legacy(pool, business, device.user_id, &manager, &link, policy)
                .await
        }
        LinkAction::Confirm => {
            infrastructure::confirm_legacy(pool, business, device.user_id, &manager, &link, policy)
                .await
                .map(|matched| matched.then_some(true))
        }
    }
    .map_err(|error| {
        eprintln!(
            "Failed to verify legacy cash link for business {business}: {}",
            movement_error_detail(&error)
        );
        ApiError::internal("Failed to verify cash posting").into_response()
    })?
    .ok_or_else(|| {
        ApiError::new(StatusCode::CONFLICT, "Cash posting could not be verified").into_response()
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
mod supplier_tests;

#[cfg(test)]
mod goods_tests;

#[cfg(test)]
mod delivery_tests;

#[cfg(test)]
mod void_tests;
