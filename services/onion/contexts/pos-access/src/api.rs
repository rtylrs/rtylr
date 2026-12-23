use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::pos::access::v1::types::{
    AssignLocationRequest, AssignLocationResponse, GetLocationRosterRequest,
    GetLocationRosterResponse, GetMemberLocationsRequest, GetMemberLocationsResponse,
    GetMyLocationsResponse, MemberLocationEntry, MyLocation, RemoveLocationRequest,
    RemoveLocationResponse, RosterEntry,
};

use crate::application::MemberLocationsService;
use crate::domain::MemberLocationError;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<MemberLocationsService>) -> Router {
    Router::new()
        .route("/pos/access/v1/my-locations", get(get_my_locations))
        .route("/pos/access/v1/member-locations", get(get_member_locations))
        .route("/pos/access/v1/location-roster", get(get_location_roster))
        .route("/pos/access/v1/assign", post(assign_location))
        .route("/pos/access/v1/remove", post(remove_location))
        .with_state(service)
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

fn parse_optional_query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

async fn resolve_business(
    service: &MemberLocationsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn has_business_wide_pos_access(auth_user: &AuthUser) -> bool {
    auth_user.runs_every_pos_location()
}

fn validate_member_locations_request(req: &GetMemberLocationsRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.user_id {
        None => violations.push("user_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("user_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    violations
}

fn validate_location_roster_request(req: &GetLocationRosterRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.location_id {
        None => violations.push("location_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("location_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn validate_assign_request(req: &AssignLocationRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.user_id {
        None => violations.push("user_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("user_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    match req.location_id {
        None => violations.push("location_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("location_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    violations
}

fn validate_remove_request(req: &RemoveLocationRequest) -> Vec<String> {
    let mut violations = Vec::new();
    match req.id {
        None => violations.push("id is required".to_string()),
        Some(value) if value <= 0 => violations.push("id must be greater than 0".to_string()),
        Some(_) => {}
    }
    violations
}

async fn get_my_locations(
    State(service): State<Arc<MemberLocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let locations = if has_business_wide_pos_access(&auth_user) {
        service.get_business_locations(business_id).await
    } else if auth_user.has_app_permission(APP_POS, "pos:orders:view") {
        service
            .get_till_locations(business_id, auth_user.user_id)
            .await
    } else {
        service
            .get_my_locations(business_id, auth_user.user_id)
            .await
    };
    let locations = match locations {
        Ok(locations) => locations,
        Err(error) => return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error),
    };
    json_response(
        StatusCode::OK,
        &GetMyLocationsResponse {
            locations: locations
                .into_iter()
                .map(|location| MyLocation {
                    location_id: location.location_id,
                    name: location.name,
                    address: location.address,
                    phone: location.phone,
                })
                .collect(),
        },
    )
}

async fn get_member_locations(
    State(service): State<Arc<MemberLocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let user_id = match parse_optional_query_i64(raw_query.as_deref(), "user_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = GetMemberLocationsRequest { user_id };
    let violations = validate_member_locations_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !has_business_wide_pos_access(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let user_id = req.user_id.unwrap_or(0);
    if user_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "user_id required");
    }
    let locations = match service.list_for_user(business_id, user_id).await {
        Ok(locations) => locations,
        Err(error) => return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error),
    };
    json_response(
        StatusCode::OK,
        &GetMemberLocationsResponse {
            locations: locations
                .into_iter()
                .map(|location| MemberLocationEntry {
                    id: location.id,
                    location_id: location.location_id,
                    can_manage_pos_users: location.can_manage_pos_users,
                    can_manage_terminals: location.can_manage_terminals,
                    can_view_reports: location.can_view_reports,
                })
                .collect(),
        },
    )
}

async fn get_location_roster(
    State(service): State<Arc<MemberLocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let location_id = match parse_optional_query_i64(raw_query.as_deref(), "location_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = GetLocationRosterRequest { location_id };
    let violations = validate_location_roster_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let location_id = req.location_id.unwrap_or(0);
    if location_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "location_id required");
    }
    let is_business_admin = has_business_wide_pos_access(&auth_user);
    if is_business_admin {
        let belongs = match service
            .location_belongs_to_business(business_id, location_id)
            .await
        {
            Ok(value) => value,
            Err(error) => return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error),
        };
        if !belongs {
            return onekit_error_response(StatusCode::NOT_FOUND, "Location not found");
        }
    } else {
        let assigned = match service
            .is_assigned_to_location(business_id, auth_user.user_id, location_id)
            .await
        {
            Ok(value) => value,
            Err(error) => return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error),
        };
        if !assigned {
            return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
        }
    }
    let mut roster = match service.get_location_roster(business_id, location_id).await {
        Ok(roster) => roster,
        Err(error) => return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error),
    };
    if is_business_admin && roster.is_empty() {
        if service
            .assign(
                business_id,
                auth_user.user_id,
                location_id,
                true,
                true,
                true,
            )
            .await
            .is_ok()
        {
            if let Ok(refreshed) = service.get_location_roster(business_id, location_id).await {
                roster = refreshed;
            }
        }
    }
    json_response(
        StatusCode::OK,
        &GetLocationRosterResponse {
            roster: roster
                .into_iter()
                .map(|entry| RosterEntry {
                    user_id: entry.user_id,
                    name: entry.name,
                    has_pin: entry.has_pin,
                    is_manager: entry.is_manager,
                    pos_role: entry.pos_role,
                })
                .collect(),
        },
    )
}

async fn assign_location(
    State(service): State<Arc<MemberLocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: AssignLocationRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_assign_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !has_business_wide_pos_access(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let user_id = req.user_id.unwrap_or(0);
    let location_id = req.location_id.unwrap_or(0);
    if user_id <= 0 || location_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "user_id and location_id required");
    }
    match service
        .assign(
            business_id,
            user_id,
            location_id,
            req.can_manage_pos_users,
            req.can_manage_terminals,
            req.can_view_reports,
        )
        .await
    {
        Ok(id) => json_response(StatusCode::OK, &AssignLocationResponse { id }),
        Err(MemberLocationError::InvalidAssignment) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid POS location assignment")
        }
        Err(error) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

async fn remove_location(
    State(service): State<Arc<MemberLocationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: RemoveLocationRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let violations = validate_remove_request(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if !has_business_wide_pos_access(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let id = req.id.unwrap_or(0);
    if id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID required");
    }
    match service.remove(business_id, id).await {
        Ok(()) => json_response(StatusCode::OK, &RemoveLocationResponse { success: true }),
        Err(error) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

#[cfg(test)]
mod my_locations_tests;
