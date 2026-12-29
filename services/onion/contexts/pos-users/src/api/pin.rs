use super::*;
use crate::domain::{history::Till, Operator};
use chrono::{DateTime, Utc};
use onion_platform::authorization::APP_POS;

async fn target(
    s: &Roster,
    u: &AuthUser,
    user: Option<i64>,
    location: Option<i64>,
) -> Result<Operator, Response> {
    let business = s
        .access
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    Ok(Operator {
        business,
        location: location.unwrap_or_default(),
        user: user.unwrap_or_default(),
    })
}

fn till(u: &AuthUser, terminal: Option<i64>) -> Till {
    Till {
        account: u.user_id,
        terminal: terminal.filter(|id| *id > 0),
    }
}

fn may_use_a_till(u: &AuthUser) -> Result<(), Response> {
    if u.has_app_permission(APP_POS, "pos:orders:view") && u.has_any_app_scope(APP_POS) {
        return Ok(());
    }
    Err(ApiError::permission_denied().into_response())
}

pub(super) async fn set(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: SetPINRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("user_id", req.user_id);
    checks.required_positive("location_id", req.location_id);
    checks.required("name", &req.name);
    checks.required("pin", &req.pin);
    checks.finish()?;
    let key = target(&s, &u, req.user_id, req.location_id).await?;
    s.set_pin(&u, key, req.name, req.pin, till(&u, None))
        .await
        .map_err(|e| failure(e, "Failed to set PIN"))?;
    Ok(json_response(
        StatusCode::OK,
        &SetPINResponse { success: true },
    ))
}
pub(super) async fn reset(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: ResetPINRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("user_id", req.user_id);
    checks.required_positive("location_id", req.location_id);
    checks.finish()?;
    let key = target(&s, &u, req.user_id, req.location_id).await?;
    s.reset_pin(&u, key, till(&u, req.terminal_id))
        .await
        .map_err(|e| failure(e, "Failed to reset PIN"))?;
    Ok(json_response(
        StatusCode::OK,
        &ResetPINResponse { success: true },
    ))
}
pub(super) async fn verify(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    Extension(gate): Extension<Arc<Gate>>,
    request: Request,
) -> Result<Response, Response> {
    let req: VerifyPOSUserPINRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", req.location_id);
    checks.required_positive("user_id", req.user_id);
    checks.required("pin", &req.pin);
    checks.finish()?;
    may_use_a_till(&u)?;
    let key = target(&s, &u, req.user_id, req.location_id).await?;
    if !s
        .till_may_sign_in(&u, key)
        .await
        .map_err(|e| failure(e, "Failed to verify PIN"))?
    {
        return Err(
            ApiError::forbidden("This device's account has no access to this location")
                .into_response(),
        );
    }
    let till = till(&u, req.terminal_id);
    s.known_register(key, till)
        .await
        .map_err(|e| failure(e, "Failed to verify PIN"))?;
    let mut result = s
        .verify_pin(key, req.pin, till, &gate)
        .await
        .map_err(|e| failure(e, "Failed to verify PIN"))?;
    result.role_management = dash();
    if let Some((token, expires)) = gate.issue_at(
        key.business,
        key.location,
        till.terminal,
        key.user,
        result.pos_user_id,
        u.user_id,
    ) {
        if let Ok(sign_in) = gate.sign_in(&token, key.business, u.user_id) {
            s.signed_in(key.business, u.user_id, sign_in).await;
        }
        result.operator_token = Some(token);
        result.operator_token_expires_at = Some(expires);
    }
    Ok(json_response(StatusCode::OK, &result))
}
/// The same person, place and end as the token sent. Only the register changes,
/// and the till's account must still be allowed to sign staff in there.
pub(super) async fn register(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    Extension(gate): Extension<Arc<Gate>>,
    request: Request,
) -> Result<Response, Response> {
    let req: PinRegisterRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    let token = req.operator_token.trim();
    checks.required("operator_token", token);
    checks.length("operator_token", Some(token), 0, 4096);
    checks.required_positive("terminal_id", Some(req.terminal_id));
    checks.finish()?;
    may_use_a_till(&u)?;
    let refused = "Failed to change the register";
    let business = target(&s, &u, None, None).await?.business;
    let operator_token = gate
        .at_register(token, business, u.user_id, req.terminal_id)
        .await
        .map_err(|_| failure(Failure::Storage, refused))?
        .ok_or_else(|| failure(Failure::SignIn, refused))?;
    let sign_in = gate
        .sign_in(token, business, u.user_id)
        .ok()
        .ok_or_else(|| failure(Failure::SignIn, refused))?;
    let key = Operator {
        business,
        location: sign_in.location,
        user: sign_in.user,
    };
    let till = till(&u, Some(req.terminal_id));
    let allowed = s.till_may_sign_in(&u, key).await;
    if !allowed.map_err(|e| failure(e, refused))? {
        return Err(ApiError::permission_denied().into_response());
    }
    s.known_register(key, till)
        .await
        .map_err(|e| failure(e, refused))?;
    Ok(json_response(
        StatusCode::OK,
        &PinRegisterResponse { operator_token },
    ))
}
/// Everything but the time comes from the token this server signed.
pub(super) async fn sign_out(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    Extension(gate): Extension<Arc<Gate>>,
    request: Request,
) -> Result<Response, Response> {
    let req: PinSignOutRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    let token = req.operator_token.trim();
    checks.required("operator_token", token);
    checks.length("operator_token", Some(token), 0, 4096);
    checks.length("occurred_at", req.occurred_at.as_deref(), 0, 64);
    checks.finish()?;
    may_use_a_till(&u)?;
    let at = req
        .occurred_at
        .as_deref()
        .map(DateTime::parse_from_rfc3339)
        .transpose()
        .map_err(|_| ApiError::bad_request("occurred_at must be an RFC 3339 time").into_response())?
        .map(|at| at.with_timezone(&Utc));
    let business = target(&s, &u, None, None).await?.business;
    let refused = "Failed to record the sign-out";
    let sign_in = gate
        .sign_in(token, business, u.user_id)
        .map_err(|_| failure(Failure::SignIn, refused))?;
    s.sign_out(business, u.user_id, sign_in, at)
        .await
        .map_err(|e| failure(e, refused))?;
    Ok(json_response(
        StatusCode::OK,
        &PinSignOutResponse { success: true },
    ))
}
