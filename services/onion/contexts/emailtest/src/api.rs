use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde_json::Value;
use voxie_contracts::contracts::devtools::emailtest::v1::types::{
    ListTemplatesResponse, SendTestEmailResponse,
};

use crate::application::EmailTestService;
use crate::domain;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(service: Arc<EmailTestService>) -> Router {
    Router::new()
        .route("/test/email/templates", get(list_templates))
        .route("/test/email", axum::routing::post(send_test_email))
        .with_state(service)
}

fn guard(auth_user: Option<Extension<AuthUser>>) -> Result<(), Response> {
    if !onion_platform::config::is_non_production() {
        return Err(onekit_error_response(StatusCode::NOT_FOUND, "Not found"));
    }
    let Some(Extension(user)) = auth_user else {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    };
    if user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    }
    Ok(())
}

async fn list_templates(
    State(service): State<Arc<EmailTestService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    if let Err(response) = guard(auth_user) {
        return response;
    }
    let templates = service.templates();
    let count = i32::try_from(templates.len()).unwrap_or(i32::MAX);
    json_response(StatusCode::OK, &ListTemplatesResponse { count, templates })
}

struct SendRequest {
    template: String,
    to: String,
    subject: String,
    data: Value,
}

fn decode_send_request(bytes: &[u8]) -> Result<SendRequest, Response> {
    let blank = bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if blank {
        return Ok(SendRequest {
            template: String::new(),
            to: String::new(),
            subject: String::new(),
            data: Value::Null,
        });
    }
    let mut value: Value = serde_json::from_slice(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    if value.is_null() {
        return Ok(SendRequest {
            template: String::new(),
            to: String::new(),
            subject: String::new(),
            data: Value::Null,
        });
    }
    let Some(object) = value.as_object_mut() else {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        ));
    };
    let take_string =
        |object: &mut serde_json::Map<String, Value>, key: &str| -> Result<String, Response> {
            match object.remove(key) {
                None | Some(Value::Null) => Ok(String::new()),
                Some(Value::String(value)) => Ok(value),
                Some(_) => Err(onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "invalid request body",
                )),
            }
        };
    let template = take_string(object, "template")?;
    let to = take_string(object, "to")?;
    let subject = take_string(object, "subject")?;
    let data = object.remove("data").unwrap_or(Value::Null);
    Ok(SendRequest {
        template,
        to,
        subject,
        data,
    })
}

async fn send_test_email(
    State(service): State<Arc<EmailTestService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let req = match decode_send_request(&bytes) {
        Ok(req) => req,
        Err(response) => return response,
    };
    if let Err(response) = guard(auth_user) {
        return response;
    }
    if req.to.is_empty() || req.template.is_empty() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "'to' and 'template' are required; GET /test/email/templates lists valid templates",
        );
    }
    if !domain::exists(&req.template) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!(
                "unknown template {}; GET /test/email/templates lists valid templates",
                req.template
            ),
        );
    }
    let subject = if req.subject.is_empty() {
        "rtylr test email".to_string()
    } else {
        req.subject.clone()
    };
    let mut data = match req.data {
        Value::Null => serde_json::Map::new(),
        Value::Object(map) => map,
        _ => return onekit_error_response(StatusCode::BAD_REQUEST, "'data' must be a JSON object"),
    };
    if !data.contains_key("Subject") {
        data.insert("Subject".into(), Value::String(subject.clone()));
    }
    if service
        .send(&req.template, &req.to, &subject, &Value::Object(data))
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "failed to enqueue test email",
        );
    }
    json_response(
        StatusCode::OK,
        &SendTestEmailResponse {
            queued: true,
            template: req.template,
            to: req.to,
        },
    )
}
