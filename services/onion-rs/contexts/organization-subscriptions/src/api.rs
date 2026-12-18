use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::Router;
use onion_platform::http::text_error_response;
use onion_platform::paddle::{
    parse_subscription_data, parse_webhook_event, verify_webhook_signature,
};

use crate::application::SubscriptionsService;
use crate::domain::allowed_webhook_event_type;

const MAX_PADDLE_WEBHOOK_BODY_BYTES: usize = 1 << 20;

pub fn router(service: Arc<SubscriptionsService>) -> Router {
    Router::new()
        .route("/subscriptions/paddle-webhook", post(paddle_webhook))
        .with_state(service)
}

async fn read_body(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_PADDLE_WEBHOOK_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            text_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "{\"error\":\"request body too large\"}",
            )
        })
}

async fn paddle_webhook(
    State(service): State<Arc<SubscriptionsService>>,
    request: Request,
) -> Response {
    let signature = request
        .headers()
        .get("Paddle-Signature")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let raw_body = match read_body(request).await {
        Ok(body) => body,
        Err(response) => return response,
    };
    if verify_webhook_signature(&raw_body, &signature).is_err() {
        return text_error_response(
            StatusCode::UNAUTHORIZED,
            "{\"error\":\"invalid webhook signature\"}",
        );
    }
    let event = match parse_webhook_event(&raw_body) {
        Ok(event) => event,
        Err(_) => {
            return text_error_response(
                StatusCode::BAD_REQUEST,
                "{\"error\":\"failed to parse webhook payload\"}",
            )
        }
    };
    if !allowed_webhook_event_type(&event.event_type) {
        return StatusCode::OK.into_response();
    }
    let data = match parse_subscription_data(event.data.as_ref()) {
        Ok(data) => data,
        Err(_) => {
            return text_error_response(
                StatusCode::BAD_REQUEST,
                "{\"error\":\"failed to parse subscription data\"}",
            )
        }
    };
    if service.handle_paddle_webhook(&event, &data).await.is_err() {
        return text_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "{\"error\":\"failed to process event\"}",
        );
    }
    StatusCode::OK.into_response()
}
