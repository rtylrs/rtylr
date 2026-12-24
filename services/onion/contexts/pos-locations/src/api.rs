use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{APP_ERP, APP_POS};
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::location::v1::types::{
    CreateLocationRequest, CreateLocationResponse, ListLocationsResponse, Location,
    UpdateLocationBody, UpdateLocationRequest, UpdateLocationResponse,
};

use crate::application::LocationsService;
use crate::domain::{LocationError, LocationInput, LocationUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
/// Every active member of a business holds this dashboard permission.
const MEMBER_PERMISSION: &str = "hub:dashboard:view";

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

#[derive(Clone, Copy)]
enum Access {
    Read,
    Manage,
}

/// Locations belong to the whole business, so Settings manages them without
/// POS: every member reads them and owners and admins change them. A POS
/// manager changes them only when their permission covers the whole business:
/// one scoped to a branch could otherwise add or deactivate any branch.
fn allowed(auth_user: &AuthUser, access: Access) -> bool {
    match access {
        Access::Read => {
            auth_user.has_dashboard_permission(MEMBER_PERMISSION)
                || auth_user.has_app_permission(APP_POS, "pos:orders:view")
        }
        Access::Manage => {
            auth_user.is_business_admin()
                || auth_user.has_business_wide_app_permission(APP_POS, "pos:employees:manage")
        }
    }
}

/// Where a location's stock comes from is an inventory decision: owners and admins make it, and
/// so does a location manager (see [`allowed`]) who also manages the ERP warehouses. Managing
/// warehouses alone does not let anyone edit a location.
fn may_choose_warehouse(auth_user: &AuthUser) -> bool {
    auth_user.is_business_admin() || auth_user.has_app_permission(APP_ERP, "erp:warehouses:manage")
}

fn write_error(error: LocationError, fallback: &str) -> Response {
    match error {
        LocationError::NotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Location not found")
        }
        LocationError::WarehouseNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Warehouse not found")
        }
        LocationError::Forbidden => onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED),
        LocationError::LimitExceeded => onekit_error_response(
            StatusCode::PAYMENT_REQUIRED,
            "Your plan's location limit has been reached",
        ),
        LocationError::Validation(message) => validation_error_response(vec![message]),
        LocationError::Other(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback)
        }
    }
}

async fn require_location_access(
    service: &LocationsService,
    auth_user: &AuthUser,
    access: Access,
) -> Result<i64, Response> {
    if !allowed(auth_user, access) {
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
        warehouse_id: location.warehouse_id,
        stock_warehouse_id: location.stock_warehouse_id,
        created_at: format_time(location.created_at),
        updated_at: format_time(location.updated_at),
    }
}

async fn list_locations(
    State(service): State<Arc<LocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match require_location_access(&service, &auth_user, Access::Read).await {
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
    let business_id = match require_location_access(&service, &auth_user, Access::Manage).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    let is_active = req.is_active.unwrap_or(true);
    let id = match service
        .create(&LocationInput {
            owner_id: auth_user.user_id,
            business_id,
            name: req.name.trim().to_string(),
            address: req.address.trim().to_string(),
            phone: req.phone.trim().to_string(),
            is_active,
            warehouse_id: req.warehouse_id,
            may_choose_warehouse: may_choose_warehouse(&auth_user),
        })
        .await
    {
        Ok(id) => id,
        Err(error) => return write_error(error, "Failed to create location"),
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
    let business_id = match require_location_access(&service, &auth_user, Access::Manage).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    let Some(body) = req.body.filter(|body| !body.name.trim().is_empty()) else {
        return validation_error_response(vec!["body: name is required".to_string()]);
    };
    match service
        .update(&LocationUpdateInput {
            id: req.id,
            owner_id: auth_user.user_id,
            business_id,
            name: body.name.trim().to_string(),
            address: body.address.trim().to_string(),
            phone: body.phone.trim().to_string(),
            is_active: body.is_active,
            warehouse_id: body.warehouse_id,
            may_choose_warehouse: may_choose_warehouse(&auth_user),
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateLocationResponse {
                message: "Location updated successfully".to_string(),
            },
        ),
        Err(error) => write_error(error, "Failed to update location"),
    }
}

#[cfg(test)]
mod tests;
