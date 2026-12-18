use super::*;
use crate::domain::paddle::PaddlePaymentError;
use axum::routing::post;
use serde::{Deserialize, Serialize};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const MAX_PADDLE_WEBHOOK_BODY_BYTES: usize = 1 << 20;

pub(super) fn routes() -> Router<Api> {
    Router::new()
        .route("/pos/orders/{id}/pay", post(pay))
        .route("/pos/payments/webhook", post(webhook))
}

#[derive(Deserialize, Default)]
struct PayOrderRequest {
    #[serde(default)]
    customer_email: String,
    #[serde(default)]
    currency: String,
}

#[derive(Serialize)]
struct PayOrderResponse {
    transaction_id: String,
    checkout_url: String,
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            onion_platform::http::onekit_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Request body too large",
            )
        })
}

fn decode_legacy_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let Some(start) = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    else {
        return Ok(T::default());
    };
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        .unwrap_or(start);
    if &bytes[start..=end] == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes).map_err(|_| {
        onion_platform::http::onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request")
    })
}

async fn pay(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(path): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let bytes = read_body_bytes(request).await?;
    let req: PayOrderRequest = decode_legacy_body(&bytes)?;
    let business = api
        .business(&user, crate::application::can_edit_items(&user))
        .await?;
    let order_id = path
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::bad_request("Invalid order id").into_response())?;
    let result = api
        .orders
        .create_paddle_payment(business, order_id, &req.customer_email, &req.currency)
        .await
        .map_err(|error| {
            match error {
                PaddlePaymentError::Missing => ApiError::not_found("Order not found"),
                PaddlePaymentError::AlreadyPaid => {
                    ApiError::new(StatusCode::CONFLICT, "Order is already paid")
                }
                PaddlePaymentError::NonPositiveTotal => {
                    ApiError::bad_request("Order total must be positive")
                }
                PaddlePaymentError::Provider(_) | PaddlePaymentError::Storage(_) => {
                    ApiError::internal("Failed to create payment")
                }
            }
            .into_response()
        })?;
    Ok(json_response(
        StatusCode::OK,
        &PayOrderResponse {
            transaction_id: result.transaction_id,
            checkout_url: result.checkout_url,
        },
    ))
}

async fn read_webhook_body(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_PADDLE_WEBHOOK_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            onion_platform::http::text_error_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "{\"error\":\"request body too large\"}",
            )
        })
}

async fn webhook(State(api): State<Api>, request: Request) -> Response {
    use onion_platform::http::text_error_response;
    use onion_platform::paddle::{
        parse_transaction_id, parse_webhook_event, verify_webhook_signature,
    };

    let signature = request
        .headers()
        .get("Paddle-Signature")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string();
    let raw_body = match read_webhook_body(request).await {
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
    if event.event_type != "transaction.completed" {
        return StatusCode::OK.into_response();
    }
    let tx_id = match parse_transaction_id(event.data.as_ref()) {
        Ok(tx_id) => tx_id,
        Err(_) => {
            return text_error_response(
                StatusCode::BAD_REQUEST,
                "{\"error\":\"failed to parse transaction data\"}",
            )
        }
    };
    if api
        .orders
        .handle_paddle_transaction_completed(&tx_id, &event.event_type, api.observer.as_ref())
        .await
        .is_err()
    {
        return text_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "{\"error\":\"failed to process transaction\"}",
        );
    }
    StatusCode::OK.into_response()
}
