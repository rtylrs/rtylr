use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::location::v1::types::{
    CreateLocationRequest, CreateLocationResponse, ListLocationsRequest, ListLocationsResponse,
    Location, UpdateLocationBody, UpdateLocationRequest, UpdateLocationResponse,
};

use crate::application::LocationsService;
use crate::domain::{LocationError, LocationInput, LocationUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<LocationsService>) -> Router {
    Router::new()
        .route(
            "/pos/location/v1/locations",
            get(list_locations).post(create_location),
        )
        .route(
            "/pos/location/v1/locations/{id}",
            axum::routing::put(update_location),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn require_location_device(
    service: &LocationsService,
    auth_user: &AuthUser,
    permission: &str,
) -> Result<i64, Response> {
    if !auth_user.has_app_permission(APP_POS, permission) {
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

fn location_payload(location: crate::domain::Location) -> Location {
    Location {
        id: location.id,
        owner_id: location.owner_id,
        name: location.name,
        address: location.address,
        phone: location.phone,
        is_active: location.is_active,
        created_at: format_time(location.created_at),
        updated_at: format_time(location.updated_at),
    }
}

async fn list_locations(
    State(service): State<Arc<LocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListLocationsRequest::default();
    let business_id = match require_location_device(&service, &auth_user, "pos:orders:view").await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let locations = match service.list(business_id).await {
        Ok(locations) => locations,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list locations",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListLocationsResponse {
            locations: locations.into_iter().map(location_payload).collect(),
        },
    )
}

async fn create_location(
    State(service): State<Arc<LocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateLocationRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    let business_id =
        match require_location_device(&service, &auth_user, "pos:employees:manage").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let is_active = req.is_active.unwrap_or(true);
    let id = match service
        .create(&LocationInput {
            owner_id: auth_user.user_id,
            business_id,
            name: req.name,
            address: req.address,
            phone: req.phone,
            is_active,
        })
        .await
    {
        Ok(id) => id,
        Err(LocationError::LimitExceeded) => {
            return onekit_error_response(
                StatusCode::PAYMENT_REQUIRED,
                "Your plan's location limit has been reached",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create location",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateLocationResponse {
            location_id: id,
            message: "Location created successfully".to_string(),
        },
    )
}

async fn update_location(
    State(service): State<Arc<LocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateLocationBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateLocationBody>(&bytes) {
            Ok(value) => Some(Box::new(value)),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        }
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateLocationRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id =
        match require_location_device(&service, &auth_user, "pos:employees:manage").await {
            Ok(id) => id,
            Err(response) => return response,
        };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    };
    if body.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if req.id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid location ID");
    }
    match service
        .update(&LocationUpdateInput {
            id: req.id,
            owner_id: auth_user.user_id,
            business_id,
            name: body.name,
            address: body.address,
            phone: body.phone,
            is_active: body.is_active,
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateLocationResponse {
                message: "Location updated successfully".to_string(),
            },
        ),
        Err(LocationError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update location",
        ),
    }
}
