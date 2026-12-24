use super::*;
use crate::domain::preferences;
fn manage(r: Recipient, u: &AuthUser) -> bool {
    r.business == u.business_id && u.is_business_admin()
}
fn check(values: &[PreferenceChoice], delivery: Option<&DeliverySettings>) -> Result<(), Response> {
    let mut checks = ContractChecks::default();
    for c in values {
        let mut fields = ContractChecks::default();
        fields.required("event_type", &c.event_type);
        fields.required("channel", &c.channel);
        checks.nested("preferences", fields);
    }
    if let Some(d) = delivery {
        let mut fields = ContractChecks::default();
        fields.required("email_mode", &d.email_mode);
        fields.required("digest_time", &d.digest_time);
        fields.required("timezone", &d.timezone);
        fields.required("quiet_start", &d.quiet_start);
        fields.required("quiet_end", &d.quiet_end);
        checks.nested("delivery", fields);
    }
    checks.finish()
}
fn invalid(reason: String) -> Response {
    let mut message = "notifications: invalid preference".to_owned();
    if !reason.is_empty() {
        message.push_str(": ");
        message.push_str(&reason)
    }
    onekit_error_response(StatusCode::BAD_REQUEST, &message)
}
pub(super) async fn read(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let r = caller(&s, &u).await?;
    let (own, team, delivery) =
        s.store.settings(r).await.map_err(|_| {
            preference_error(PreferenceError::Storage, "load notification settings")
        })?;
    let (preferences, workspace) = preferences::resolve(own, team);
    Ok(json_response(
        StatusCode::OK,
        &GetPreferencesResponse {
            preferences,
            workspace,
            delivery: Some(Box::new(delivery)),
            can_manage_workspace: manage(r, &u),
        },
    ))
}
pub(super) async fn save(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let body: UpdatePreferencesRequest = contract_body(request).await?;
    check(&body.preferences, body.delivery.as_deref())?;
    let r = caller(&s, &u).await?;
    preferences::validate(&body.preferences, body.delivery.as_deref()).map_err(invalid)?;
    s.store
        .save_settings(r, false, body.preferences, body.delivery.map(|d| *d))
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "save notification settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdatePreferencesResponse {
            message: "Notification settings saved".into(),
        },
    ))
}
pub(super) async fn workspace(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let body: UpdateWorkspaceDefaultsRequest = contract_body(request).await?;
    check(&body.preferences, None)?;
    let r = caller(&s, &u).await?;
    if !manage(r, &u) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    }
    preferences::validate(&body.preferences, None).map_err(invalid)?;
    s.store
        .save_settings(r, true, body.preferences, None)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "save workspace defaults"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateWorkspaceDefaultsResponse {
            message: "Workspace defaults saved".into(),
        },
    ))
}
pub(super) async fn reset(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let r = caller(&s, &u).await?;
    s.store
        .reset(r)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "reset notification settings"))?;
    Ok(json_response(
        StatusCode::OK,
        &ResetPreferencesResponse {
            message: "Workspace defaults restored".into(),
        },
    ))
}
