use crate::{application::Roster, domain::Failure};
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, patch},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    config::HUB_APP_URL,
    errors::ApiError,
    http::{contract_body, json_response, parse_query_i64, ContractChecks},
};
use std::sync::Arc;
use voxie_contracts::contracts::pos::user::v1::types::*;

use onion_pos_orders::application::{resume::Gate, Orders};
pub fn router(roster: Roster, orders: Orders, gate: Arc<Gate>) -> Router {
    Router::new()
        .route("/pos/user/v1/users/set-pin", axum::routing::post(pin::set))
        .route(
            "/pos/user/v1/users/reset-pin",
            axum::routing::post(pin::reset),
        )
        .route(
            "/pos/user/v1/users/verify-pin",
            axum::routing::post(pin::verify).layer(Extension(gate.clone())),
        )
        .route(
            "/pos/user/v1/pin-register",
            axum::routing::post(pin::register).layer(Extension(gate.clone())),
        )
        .route(
            "/pos/user/v1/pin-sign-out",
            axum::routing::post(pin::sign_out).layer(Extension(gate.clone())),
        )
        .route(
            "/pos/user/v1/register-staff",
            get(staff).layer(Extension((orders, gate))),
        )
        .route("/pos/user/v1/users", get(list).post(create))
        .route("/pos/user/v1/users/update", patch(update))
        .route("/pos/user/v1/users/deactivate", patch(deactivate))
        .with_state(Arc::new(roster))
}
#[cfg(test)]
mod people_tests;
mod pin;
async fn staff(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    Extension((orders, gate)): Extension<(Orders, Arc<Gate>)>,
    RawQuery(raw): RawQuery,
    request: Request,
) -> Result<Response, Response> {
    use onion_platform::http::parse_query_i32;
    let raw = raw.as_deref();
    let req = ListRegisterStaffRequest {
        location_id: parse_query_i64(raw, "location_id")?,
        page: Some(parse_query_i32(raw, "page")?),
        page_size: Some(parse_query_i32(raw, "page_size")?),
    };
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", Some(req.location_id));
    checks.finish()?;
    let b = s
        .access
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    onion_pos_orders::api::register_access(&orders, &gate, &u, b, req.location_id, request).await?;
    let (limit, offset) = crate::domain::staff_page(
        req.page.unwrap_or_default(),
        req.page_size.unwrap_or_default(),
    );
    let rows = s
        .repository
        .staff(b, req.location_id, limit, offset)
        .await
        .map_err(|_| ApiError::internal("Failed to list staff").into_response())?;
    let has_more = rows.len() > limit as usize;
    let staff = rows
        .into_iter()
        .take(limit as usize)
        .map(|(pos_user_id, user_id, name)| RegisterStaffMember {
            pos_user_id,
            user_id,
            name,
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ListRegisterStaffResponse { staff, has_more },
    ))
}
fn dash() -> Option<Box<RoleManagementManagedInDash>> {
    Some(Box::new(RoleManagementManagedInDash {
        code: "ROLE_MANAGEMENT_MANAGED_IN_DASH".into(),
        dash_url: format!("{}/team", HUB_APP_URL.trim_end_matches('/')),
    }))
}
fn failure(e: Failure, message: &str) -> Response {
    if let Failure::NotAssignedHere = e {
        // The POS tells this apart from a till account without access by its code.
        let body: std::collections::HashMap<&str, &str> = [
            ("code", "POS_NOT_ASSIGNED_TO_LOCATION"),
            ("message", "Not assigned to this location"),
        ]
        .into();
        return json_response(StatusCode::FORBIDDEN, &body);
    }
    match e {
        Failure::NotAssignedHere => ApiError::permission_denied(),
        Failure::NotAssigned => ApiError::bad_request("Not assigned to this location"),
        Failure::Forbidden => ApiError::permission_denied(),
        Failure::AlreadySet => ApiError::new(
            StatusCode::CONFLICT,
            "A PIN is already set. Ask a manager to reset it.",
        ),
        Failure::Credentials | Failure::WrongPin | Failure::Locked(_) => {
            ApiError::unauthorized("Invalid credentials")
        }
        Failure::WeakPin => ApiError::bad_request("PIN must be 6 to 12 digits"),
        Failure::Invalid => ApiError::bad_request("Invalid input"),
        Failure::User => ApiError::not_found("User not found"),
        Failure::Location => ApiError::not_found("Location not found"),
        Failure::Terminal => ApiError::not_found("Register not found"),
        // Not a 401: the device is signed in, and no later try would be accepted.
        Failure::SignIn => ApiError::bad_request("Invalid PIN sign-in"),
        Failure::Storage => ApiError::internal(message),
    }
    .into_response()
}
async fn business(s: &Roster, u: &AuthUser) -> Result<i64, Response> {
    s.management(u)
        .await
        .ok_or_else(|| ApiError::permission_denied().into_response())
}
async fn list(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let req = ListPOSUsersRequest {
        location_id: parse_query_i64(raw.as_deref(), "location_id")?,
    };
    let b = business(&s, &u).await?;
    let mut users = s
        .repository
        .list(b, req.location_id)
        .await
        .map_err(|_| ApiError::internal("Failed to list POS users").into_response())?;
    for user in &mut users {
        user.role_management = dash()
    }
    Ok(json_response(
        StatusCode::OK,
        &ListPOSUsersResponse { users },
    ))
}
async fn create(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: CreatePOSUserRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("user_id", req.user_id);
    checks.required_positive("location_id", req.location_id);
    checks.required("name", &req.name);
    checks.required("pin", &req.pin);
    checks.required_nonnegative("hourly_rate", Some(req.hourly_rate));
    checks.finish()?;
    let b = business(&s, &u).await?;
    let id = s
        .create(b, u.user_id, req)
        .await
        .map_err(|e| failure(e, "Failed to create POS user"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreatePOSUserResponse {
            id,
            role_management: dash(),
        },
    ))
}
async fn update(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: UpdatePOSUserRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("id", req.id);
    checks.required("name", &req.name);
    checks.required_nonnegative("hourly_rate", Some(req.hourly_rate));
    checks.finish()?;
    let b = business(&s, &u).await?;
    s.update(b, u.user_id, req)
        .await
        .map_err(|e| failure(e, "Failed to update POS user"))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdatePOSUserResponse {
            success: true,
            role_management: dash(),
        },
    ))
}
async fn deactivate(
    State(s): State<Arc<Roster>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req: DeactivatePOSUserRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("id", req.id);
    checks.finish()?;
    let b = business(&s, &u).await?;
    s.deactivate(b, req.id.unwrap_or_default())
        .await
        .map_err(|e| failure(e, "Failed to deactivate POS user"))?;
    Ok(json_response(
        StatusCode::OK,
        &DeactivatePOSUserResponse { success: true },
    ))
}
