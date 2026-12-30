use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use chrono::NaiveDate;
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::pos::receipt::v1::types::{
    EmailReceiptRequest, EmailReceiptResponse, ListReceiptsRequest, ListReceiptsResponse, Receipt,
};

use crate::application::ReceiptsService;
use crate::domain::Receipt as DomainReceipt;
use crate::domain::ReceiptError;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW: &str = "pos:orders:view";

pub fn router(service: Arc<ReceiptsService>) -> Router {
    Router::new()
        .route("/pos/receipt/v1/receipts", get(list_receipts))
        .route("/pos/receipt/v1/receipts/{id}/email", post(email_receipt))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn valid_go_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) {
        return Ok(T::default());
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Ok(T::default()),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
    }
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn resolve_business(
    service: &ReceiptsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 || !auth_user.has_app_permission(APP_POS, VIEW) {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn to_contract_receipt(receipt: DomainReceipt) -> Receipt {
    Receipt {
        id: receipt.id,
        order_number: receipt.order_number,
        customer_name: receipt.customer_name,
        total: receipt.total,
        payment_method: receipt.payment_method,
        payment_status: receipt.payment_status.as_str().to_string(),
        paid_at: format_time(receipt.paid_at),
        ..Default::default()
    }
}

async fn list_receipts(
    State(service): State<Arc<ReceiptsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let req = ListReceiptsRequest {
        from_date: first_query_value(raw_query.as_deref(), "from").unwrap_or_default(),
        to_date: first_query_value(raw_query.as_deref(), "to").unwrap_or_default(),
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !req.from_date.is_empty() && !valid_go_date(&req.from_date) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "from must be a valid date in YYYY-MM-DD format",
        );
    }
    if !req.to_date.is_empty() && !valid_go_date(&req.to_date) {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "to must be a valid date in YYYY-MM-DD format",
        );
    }
    let receipts = match service
        .list(business_id, &req.from_date, &req.to_date)
        .await
    {
        Ok(receipts) => receipts,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list receipts",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListReceiptsResponse {
            receipts: receipts.into_iter().map(to_contract_receipt).collect(),
        },
    )
}

async fn email_receipt(
    State(service): State<Arc<ReceiptsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: EmailReceiptRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let path_id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = path_id;

    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid receipt ID");
    }
    let email = req.email.trim();
    if email.is_empty() || !email.contains('@') {
        return onekit_error_response(StatusCode::BAD_REQUEST, "A valid email is required");
    }
    match service.email_receipt(business_id, req.id, email).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &EmailReceiptResponse {
                message: "Receipt sent".to_string(),
            },
        ),
        Err(ReceiptError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Receipt not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to send receipt email",
        ),
    }
}
