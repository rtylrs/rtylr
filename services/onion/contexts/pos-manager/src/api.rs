use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_POS;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use onion_platform::posoperator::{token_from, SignIns};
use voxie_contracts::contracts::pos::manager::v1::types::{
    SetPINRequest, SetPINResponse, VerifyPINRequest, VerifyPINResponse,
};

use crate::application::ManagerService;
use crate::domain::{ManagerError, Override, SetPinInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const INVALID_PIN_MESSAGE: &str = "Invalid PIN";
const SET_PIN_DENIED_MESSAGE: &str = "Could not verify your credentials";

pub fn router(service: Arc<ManagerService>, sign_ins: Arc<dyn SignIns>) -> Router {
    Router::new()
        .route(
            "/pos/manager/v1/verify",
            post(verify_pin).layer(Extension(sign_ins)),
        )
        .route("/pos/manager/v1/set-pin", post(set_pin))
        .with_state(service)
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

fn has_pos_manager_override(auth_user: &AuthUser) -> bool {
    auth_user.has_app_permission(APP_POS, "pos:orders:view") && auth_user.has_any_app_scope(APP_POS)
}

fn can_set_manager_pin(auth_user: &AuthUser) -> bool {
    let Some(access) = auth_user.effective_access.as_ref() else {
        return false;
    };
    access.is_owner && auth_user.has_any_app_scope(APP_POS)
}

async fn resolve_business(service: &ManagerService, auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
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

async fn verify_pin(
    State(service): State<Arc<ManagerService>>,
    Extension(sign_ins): Extension<Arc<dyn SignIns>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let token = token_from(request.extensions());
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: VerifyPINRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.pin.is_empty() {
        violations.push("pin is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    if !has_pos_manager_override(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let asked = match sign_ins.who(&token, business_id, auth_user.user_id).await {
        Ok(asked) => asked,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to check PIN sign-in",
            )
        }
    };
    let verified = service.verify_pin(business_id, req.pin.trim()).await;
    let outcome = match &verified {
        Ok(result) if result.valid => Some(Override::Allowed(result.staff_id)),
        Err(ManagerError::WrongPin) => Some(Override::Refused),
        Err(ManagerError::Locked(until)) => Some(Override::Locked(*until)),
        _ => None,
    };
    if let Some(outcome) = outcome {
        service.record_override(business_id, asked, outcome).await;
    }
    let result = match verified {
        Ok(result) => result,
        Err(ManagerError::InvalidPin | ManagerError::Locked(_) | ManagerError::WrongPin) => {
            return onekit_error_response(StatusCode::UNAUTHORIZED, INVALID_PIN_MESSAGE)
        }
        Err(error) => {
            eprintln!("pos_manager verify-pin failed for business {business_id}: {error}");
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to verify PIN",
            );
        }
    };
    if !result.valid {
        return onekit_error_response(StatusCode::UNAUTHORIZED, INVALID_PIN_MESSAGE);
    }
    json_response(
        StatusCode::OK,
        &VerifyPINResponse {
            valid: true,
            staff_id: result.staff_id,
            message: "PIN verified".to_string(),
        },
    )
}

async fn set_pin(
    State(service): State<Arc<ManagerService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SetPINRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.staff_id <= 0 {
        violations.push("staff_id must be greater than 0".to_string());
    }
    if req.pin.is_empty() {
        violations.push("pin is required".to_string());
    }
    if req.current_password.is_empty() {
        violations.push("current_password is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    if !can_set_manager_pin(&auth_user) {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = SetPinInput {
        owner_id: auth_user.user_id,
        business_id,
        staff_id: req.staff_id,
        pin: req.pin,
        current_password: req.current_password,
        actor_ip: auth_user.ip.clone(),
    };
    match service.set_pin(input).await {
        Ok(()) => json_response(StatusCode::OK, &SetPINResponse { success: true }),
        Err(ManagerError::SetPinNotAuthorized) => {
            onekit_error_response(StatusCode::UNAUTHORIZED, SET_PIN_DENIED_MESSAGE)
        }
        Err(error @ ManagerError::WeakPin(_)) => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string())
        }
        Err(ManagerError::InvalidSetPin) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Invalid manager PIN request")
        }
        Err(error) => {
            eprintln!(
                "pos_manager set-pin failed for business {business_id} staff {}: {error}",
                req.staff_id
            );
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to set PIN")
        }
    }
}

#[cfg(test)]
mod tests;
