mod inbox;
#[cfg(test)]
mod profile_tests;
mod unsubscribe;
pub use inbox::inbox_router;
pub use unsubscribe::public_router;

use crate::{application::Profiles, domain::ProfileError};
use axum::{
    extract::{Request, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{json_response, onekit_error_response, read_limited_body, validation_error_response},
};
use voxie_contracts::contracts::hub::notification::v1::types::{
    GetNotificationProfileResponse, GetPushConfigResponse, UpdateNotificationProfileRequest,
    UpdateNotificationProfileResponse,
};

pub fn router(service: Profiles) -> Router {
    Router::new()
        .route(
            "/hub/notification/v1/push/subscriptions",
            axum::routing::post(subscribe),
        )
        .route(
            "/hub/notification/v1/push/subscriptions/remove",
            axum::routing::post(unsubscribe),
        )
        .route(
            "/hub/notification/v1/profile",
            get(profile).put(save_profile),
        )
        .route("/hub/notification/v1/push/config", get(push_config))
        .with_state(service)
}
use onion_platform::http::{contract_body, ContractChecks};
use voxie_contracts::contracts::hub::notification::v1::types::{
    RegisterPushSubscriptionRequest, RegisterPushSubscriptionResponse,
    RemovePushSubscriptionRequest, RemovePushSubscriptionResponse,
};
async fn subscribe(
    State(s): State<Profiles>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    use crate::application::PushError;
    let body: RegisterPushSubscriptionRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("endpoint", &body.endpoint);
    checks.required("p256dh", &body.p256dh);
    checks.required("auth", &body.auth);
    checks.finish()?;
    let sub = onion_platform::webpush::Subscription {
        endpoint: body.endpoint,
        p256dh: body.p256dh,
        auth: body.auth,
    };
    s.subscribe(u.user_id, sub).await.map_err(|e| match e {
        PushError::Disabled => {
            onekit_error_response(StatusCode::CONFLICT, "Push is not set up on this server")
        }
        PushError::Invalid => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Not a valid push subscription")
        }
        PushError::Storage => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to turn on push")
        }
    })?;
    Ok(json_response(
        StatusCode::OK,
        &RegisterPushSubscriptionResponse {
            message: "Push is on for this browser".into(),
        },
    ))
}
async fn unsubscribe(
    State(s): State<Profiles>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: RemovePushSubscriptionRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("endpoint", &body.endpoint);
    checks.finish()?;
    s.unsubscribe(u.user_id, &body.endpoint)
        .await
        .map_err(|e| inbox::preference_error(e, "turn off push"))?;
    Ok(json_response(
        StatusCode::OK,
        &RemovePushSubscriptionResponse {
            message: "Push is off for this browser".into(),
        },
    ))
}

async fn profile(
    State(service): State<Profiles>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    match service.language(user.user_id).await {
        Ok((language, chosen)) => json_response(
            StatusCode::OK,
            &GetNotificationProfileResponse {
                language,
                chosen: Some(chosen),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to load your language",
        ),
    }
}

async fn save_profile(
    State(service): State<Profiles>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let Ok(bytes) = read_limited_body(request.into_body(), 4 << 20).await else {
        return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large");
    };
    let req = match decode_profile(&bytes) {
        Ok(req) => req,
        Err(message) => return onekit_error_response(StatusCode::BAD_REQUEST, &message),
    };
    if req.language.is_empty() {
        return validation_error_response(vec!["language is required".into()]);
    }
    let chosen = req.chosen.unwrap_or(false);
    match service
        .set_language(user.user_id, &req.language, chosen)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateNotificationProfileResponse {
                message: "Language saved".into(),
            },
        ),
        Err(ProfileError::UnknownLanguage) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "language must be en, ar or fr")
        }
        Err(ProfileError::Storage) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to save your language",
        ),
    }
}

fn decode_profile(bytes: &[u8]) -> Result<UpdateNotificationProfileRequest, String> {
    use serde_json::Value;
    fn kind(value: &Value) -> &'static str {
        match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(Default::default());
    }
    let body: Value = serde_json::from_slice(bytes).map_err(|error| {
        if error.is_eof() {
            "invalid JSON: unexpected end of JSON input".to_owned()
        } else {
            "invalid request body".to_owned()
        }
    })?;
    let fields = match body {
        Value::Null => return Ok(Default::default()),
        Value::Object(fields) => fields,
        other => return Err(format!("expected object, got {}", kind(&other))),
    };
    let mut req = UpdateNotificationProfileRequest::default();
    for (name, value) in fields {
        if name.eq_ignore_ascii_case("language") {
            match value {
                Value::Null => (),
                Value::String(language) => req.language = language,
                other => return Err(format!("language: expected string, got {}", kind(&other))),
            }
        } else if name.eq_ignore_ascii_case("chosen") {
            match value {
                Value::Null => (),
                Value::Bool(chosen) => req.chosen = Some(chosen),
                other => return Err(format!("chosen: expected boolean, got {}", kind(&other))),
            }
        }
    }
    Ok(req)
}

async fn push_config(
    State(service): State<Profiles>,
    Extension(_): Extension<AuthUser>,
) -> Response {
    json_response(
        StatusCode::OK,
        &GetPushConfigResponse {
            enabled: !service.push_key.is_empty(),
            public_key: service.push_key,
        },
    )
}
