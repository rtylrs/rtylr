use super::*;
use crate::domain::Operator;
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
    s.set_pin(&u, key, req.name, req.pin)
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
    s.reset_pin(&u, key)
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
    if !u.has_app_permission(APP_POS, "pos:orders:view") || !u.has_any_app_scope(APP_POS) {
        return Err(ApiError::permission_denied().into_response());
    }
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
    let mut result = s
        .verify_pin(key, req.pin, &gate)
        .await
        .map_err(|e| failure(e, "Failed to verify PIN"))?;
    result.role_management = dash();
    if let Some((token, expires)) = gate.issue(
        key.business,
        key.location,
        key.user,
        result.pos_user_id,
        u.user_id,
    ) {
        result.operator_token = Some(token);
        result.operator_token_expires_at = Some(expires);
    }
    Ok(json_response(StatusCode::OK, &result))
}
