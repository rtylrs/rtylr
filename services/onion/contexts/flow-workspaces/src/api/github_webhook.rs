use super::*;
use crate::application::github_webhook::WebhookError;
use crate::domain::github_webhook::WebhookOutcome;
use axum::body::Body;
use axum::http::HeaderMap;
use hmac::{Hmac, Mac};
use onion_platform::http::raw_json_response;
use sha2::Sha256;

const MAX_BODY_BYTES: usize = 1 << 20;
const MAX_HEADER_LEN: usize = 64;
const ERROR_UNCONFIGURED: &str = r#"{"error":"github webhooks are not configured"}"#;
const ERROR_TOO_LARGE: &str = r#"{"error":"request body too large"}"#;
const ERROR_READ_BODY: &str = r#"{"error":"failed to read request body"}"#;
const ERROR_SIGNATURE: &str = r#"{"error":"invalid webhook signature"}"#;
const ERROR_HEADERS: &str = r#"{"error":"missing or invalid delivery headers"}"#;
const ERROR_PAYLOAD: &str = r#"{"error":"failed to parse webhook payload"}"#;
const ERROR_PROCESSING: &str = r#"{"error":"failed to process event"}"#;

pub async fn webhook(State(s): State<Arc<Workspaces>>, headers: HeaderMap, body: Body) -> Response {
    let secret = crate::application::github_webhook_secret_from_env();
    let secret = secret.as_slice();
    if secret.is_empty() {
        return raw_json_response(StatusCode::SERVICE_UNAVAILABLE, ERROR_UNCONFIGURED);
    }
    let body = match axum::body::to_bytes(body, MAX_BODY_BYTES).await {
        Ok(body) => body,
        Err(error) if is_length_limit(&error) => {
            return raw_json_response(StatusCode::PAYLOAD_TOO_LARGE, ERROR_TOO_LARGE);
        }
        Err(_) => return raw_json_response(StatusCode::BAD_REQUEST, ERROR_READ_BODY),
    };
    let signature = header(&headers, "x-hub-signature-256");
    if !verify_webhook_signature(secret, &body, signature) {
        return raw_json_response(StatusCode::UNAUTHORIZED, ERROR_SIGNATURE);
    }
    let delivery_id = header(&headers, "x-github-delivery");
    let event = header(&headers, "x-github-event");
    if delivery_id.is_empty()
        || event.is_empty()
        || delivery_id.len() > MAX_HEADER_LEN
        || event.len() > MAX_HEADER_LEN
    {
        return raw_json_response(StatusCode::BAD_REQUEST, ERROR_HEADERS);
    }
    match s.handle_github_webhook(delivery_id, event, &body).await {
        Ok(WebhookOutcome::Ignored) => {
            raw_json_response(StatusCode::ACCEPTED, r#"{"status":"ignored"}"#)
        }
        Ok(WebhookOutcome::Duplicate) => {
            raw_json_response(StatusCode::OK, r#"{"status":"duplicate"}"#)
        }
        Ok(WebhookOutcome::Processed) => {
            raw_json_response(StatusCode::OK, r#"{"status":"processed"}"#)
        }
        Err(WebhookError::Payload) => raw_json_response(StatusCode::BAD_REQUEST, ERROR_PAYLOAD),
        Err(WebhookError::Processing) => {
            eprintln!("github webhook processing failed (event: {event}, delivery: {delivery_id})");
            raw_json_response(StatusCode::INTERNAL_SERVER_ERROR, ERROR_PROCESSING)
        }
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
}

fn is_length_limit(error: &axum::Error) -> bool {
    std::error::Error::source(error)
        .is_some_and(|source| source.is::<http_body_util::LengthLimitError>())
}

fn verify_webhook_signature(secret: &[u8], body: &[u8], header: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    let Some(digest) = header.strip_prefix("sha256=") else {
        return false;
    };
    let Some(got) = decode_hex(digest) else {
        return false;
    };
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(body);
    mac.verify_slice(&got).is_ok()
}

fn decode_hex(raw: &str) -> Option<[u8; 32]> {
    if raw.len() != 64 {
        return None;
    }
    let bytes = raw.as_bytes();
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        let high = hex_digit(bytes[index * 2])?;
        let low = hex_digit(bytes[index * 2 + 1])?;
        *slot = (high << 4) | low;
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_matches_github_example() {
        let secret = b"It's a Secret to Everybody";
        let body = b"Hello, World!";
        let header = "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17";
        assert!(verify_webhook_signature(secret, body, header));
        assert!(!verify_webhook_signature(secret, b"Hello, World?", header));
        assert!(!verify_webhook_signature(b"", body, header));
        assert!(!verify_webhook_signature(secret, body, "sha1=00"));
        assert!(!verify_webhook_signature(secret, body, "sha256=zz"));
    }
}
