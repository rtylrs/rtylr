use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::service::v1::types::{
    BookingService, CreateServiceRequest, CreateServiceResponse, DeleteServiceResponse,
    ListServicesRequest, ListServicesResponse, UpdateServiceRequest, UpdateServiceResponse,
};

use crate::application::BookingServicesDomainService;
use crate::domain::{money_from_float64, BookingServiceInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingServicesDomainService>) -> Router {
    Router::new()
        .route(
            "/booking/service/v1/services",
            get(list_services).post(create_service),
        )
        .route(
            "/booking/service/v1/services/{id}",
            axum::routing::put(update_service).delete(delete_service),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn service_payload(service: crate::domain::BookingService) -> BookingService {
    BookingService {
        id: service.id,
        owner_id: service.owner_id,
        business_id: service.business_id,
        name: service.name,
        description: service.description,
        duration_minutes: service.duration_minutes,
        price: service.price_cents as f64 / 100.0,
        color: service.color,
        is_active: service.is_active,
        created_at: format_time(service.created_at),
        updated_at: format_time(service.updated_at),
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

fn validate_service(name: &str, duration_minutes: Option<i32>, price: f64) -> Vec<String> {
    let mut violations = Vec::new();
    if name.is_empty() {
        violations.push("name is required".to_string());
    }
    match duration_minutes {
        None => violations.push("duration_minutes is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("duration_minutes must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if price < 0.0 {
        violations.push("price must be greater than or equal to 0".to_string());
    }
    violations
}

fn build_service_input(
    name: &str,
    description: String,
    duration_minutes: Option<i32>,
    price: f64,
    color: String,
    is_active: bool,
) -> Result<BookingServiceInput, Response> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Name is required",
        ));
    }
    let duration_minutes = duration_minutes.unwrap_or(0);
    if duration_minutes <= 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "duration_minutes must be greater than 0",
        ));
    }
    let Some(price_cents) = money_from_float64(price) else {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "price must be a valid monetary amount",
        ));
    };
    if price_cents < 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "price must not be negative",
        ));
    }
    Ok(BookingServiceInput {
        name,
        description,
        duration_minutes,
        price_cents,
        color,
        is_active,
    })
}

async fn resolve_business(
    service: &BookingServicesDomainService,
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

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_services(
    State(service): State<Arc<BookingServicesDomainService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListServicesRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let services = match service.list(business_id).await {
        Ok(services) => services,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list booking services",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListServicesResponse {
            services: services.into_iter().map(service_payload).collect(),
        },
    )
}

async fn create_service(
    State(service): State<Arc<BookingServicesDomainService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateServiceRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_service(&req.name, req.duration_minutes, req.price);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let input = match build_service_input(
        &req.name,
        req.description,
        req.duration_minutes,
        req.price,
        req.color,
        req.is_active,
    ) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service.create(business_id, &input).await {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create booking service",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateServiceResponse {
            id,
            message: "Booking service created".to_string(),
        },
    )
}

async fn update_service(
    State(service): State<Arc<BookingServicesDomainService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateServiceRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    violations.extend(validate_service(&req.name, req.duration_minutes, req.price));
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let input = match build_service_input(
        &req.name,
        req.description,
        req.duration_minutes,
        req.price,
        req.color,
        req.is_active,
    ) {
        Ok(input) => input,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.update(business_id, req.id, &input).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update booking service",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateServiceResponse {
            message: "Booking service updated".to_string(),
        },
    )
}

async fn delete_service(
    State(service): State<Arc<BookingServicesDomainService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete(business_id, id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete booking service",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteServiceResponse {
            message: "Booking service deleted".to_string(),
        },
    )
}
