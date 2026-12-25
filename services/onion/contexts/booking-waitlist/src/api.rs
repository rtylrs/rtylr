use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::waitlist::v1::types::{
    CreateEntryRequest, CreateEntryResponse, ListEntriesResponse, UpdateEntryRequest,
    UpdateEntryResponse, WaitlistEntry,
};

use crate::application::BookingWaitlistService;
use crate::domain::{WaitlistError, WaitlistInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingWaitlistService>) -> Router {
    Router::new()
        .route(
            "/booking/waitlist/v1/entries",
            get(list_entries).post(create_entry),
        )
        .route(
            "/booking/waitlist/v1/entries/{id}",
            axum::routing::put(update_entry),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn entry_payload(entry: crate::domain::WaitlistEntry) -> WaitlistEntry {
    WaitlistEntry {
        id: entry.id,
        owner_id: entry.owner_id,
        business_id: entry.business_id,
        service_id: entry.service_id,
        customer_name: entry.customer_name,
        customer_email: entry.customer_email,
        customer_phone: entry.customer_phone,
        preferred_date: entry.preferred_date,
        preferred_time: entry.preferred_time,
        status: entry.status,
        created_at: format_time(entry.created_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn resolve_business(
    service: &BookingWaitlistService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id == 0 {
        return Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn build_input(
    req_service_id: i64,
    customer_name: &str,
    customer_email: String,
    customer_phone: String,
    preferred_date: String,
    preferred_time: String,
    status: String,
    require_name: bool,
) -> Result<WaitlistInput, Response> {
    let customer_name = customer_name.trim().to_string();
    if require_name && customer_name.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "customer_name is required",
        ));
    }
    Ok(WaitlistInput {
        service_id: req_service_id,
        customer_name,
        customer_email,
        customer_phone,
        preferred_date,
        preferred_time,
        status,
        marketing_opt_in: false,
    })
}

fn map_write_error(error: WaitlistError, fallback: &str) -> Response {
    match error {
        WaitlistError::ServiceNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Booking service not found")
        }
        WaitlistError::WaitlistEntryNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Waitlist entry not found")
        }
        WaitlistError::PreferredDateInvalid => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "preferred_date must be in YYYY-MM-DD format",
        ),
        WaitlistError::PreferredTimeInvalid => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "preferred_time must be in HH:MM or HH:MM:SS format",
        ),
        WaitlistError::Other(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback)
        }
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

async fn list_entries(
    State(service): State<Arc<BookingWaitlistService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let entries = match service.list(business_id).await {
        Ok(entries) => entries,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list waitlist",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListEntriesResponse {
            entries: entries.into_iter().map(entry_payload).collect(),
        },
    )
}

async fn create_entry(
    State(service): State<Arc<BookingWaitlistService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateEntryRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.customer_name.is_empty() {
        return validation_error_response(vec!["customer_name is required".to_string()]);
    }
    let input = match build_input(
        req.service_id,
        &req.customer_name,
        req.customer_email,
        req.customer_phone,
        req.preferred_date,
        req.preferred_time,
        String::new(),
        true,
    ) {
        Ok(input) => WaitlistInput {
            marketing_opt_in: req.marketing_opt_in == Some(true),
            ..input
        },
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service.create(business_id, &input).await {
        Ok(id) => id,
        Err(error) => return map_write_error(error, "Failed to create waitlist entry"),
    };
    json_response(
        StatusCode::OK,
        &CreateEntryResponse {
            id,
            message: "Waitlist entry created".to_string(),
        },
    )
}

async fn update_entry(
    State(service): State<Arc<BookingWaitlistService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateEntryRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let input = match build_input(
        req.service_id,
        &req.customer_name,
        req.customer_email,
        req.customer_phone,
        req.preferred_date,
        req.preferred_time,
        req.status,
        false,
    ) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.update(business_id, req.id, &input).await {
        return map_write_error(error, "Failed to update waitlist entry");
    }
    json_response(
        StatusCode::OK,
        &UpdateEntryResponse {
            message: "Waitlist entry updated".to_string(),
        },
    )
}
