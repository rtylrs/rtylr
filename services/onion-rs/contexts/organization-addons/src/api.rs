use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hub::app::v1::types::{
    Addon, AddonStatusRequest, AddonStatusResponse, DisableAddonRequest, DisableAddonResponse,
    EnableAddonRequest, EnableAddonResponse, ListAddonsRequest, ListAddonsResponse,
};

use crate::application::AddonsService;
use crate::domain::{AddonError, BusinessAddon};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<AddonsService>) -> Router {
    Router::new()
        .route("/hub/app/v1/addons", get(list_addons))
        .route("/hub/app/v1/addons/{addon_id}/status", get(addon_status))
        .route("/hub/app/v1/addons/{addon_id}/enable", patch(enable_addon))
        .route(
            "/hub/app/v1/addons/{addon_id}/disable",
            patch(disable_addon),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> Option<String> {
    value.map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

fn addon_payload(addon: BusinessAddon) -> Addon {
    Addon {
        id: addon.addon_id,
        name: addon.name,
        description: addon.description,
        icon: addon.icon,
        price: addon.price_cents as f64 / 100.0,
        is_free: addon.is_free,
        is_enabled: addon.is_enabled,
        enabled_at: format_time(addon.enabled_at),
        disabled_at: format_time(addon.disabled_at),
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

fn authenticated(auth_user: Option<Extension<AuthUser>>) -> Result<AuthUser, Response> {
    auth_user
        .map(|Extension(user)| user)
        .ok_or_else(|| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_addons(
    State(service): State<Arc<AddonsService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let _ = ListAddonsRequest::default();
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let addons = match service.list_for_business(auth_user.business_id).await {
        Ok(addons) => addons,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list addons",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListAddonsResponse {
            addons: addons.into_iter().map(addon_payload).collect(),
        },
    )
}

async fn addon_status(
    State(service): State<Arc<AddonsService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(addon_id): Path<String>,
) -> Response {
    let req = AddonStatusRequest {
        addon_id: addon_id.clone(),
    };
    if req.addon_id.is_empty() {
        return validation_error_response(vec!["addon_id is required".to_string()]);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    let is_enabled = service.is_enabled(auth_user.business_id, &addon_id).await;
    json_response(StatusCode::OK, &AddonStatusResponse { is_enabled })
}

async fn enable_addon(
    State(service): State<Arc<AddonsService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(addon_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: EnableAddonRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.addon_id = addon_id;
    if req.addon_id.is_empty() {
        return validation_error_response(vec!["addon_id is required".to_string()]);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if req.addon_id.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Addon ID is required");
    }
    match service.enable(auth_user.business_id, &req.addon_id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &EnableAddonResponse {
                message: "Addon enabled".to_string(),
            },
        ),
        Err(AddonError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Addon not found")
        }
        Err(AddonError::NotEntitled) => onekit_error_response(
            StatusCode::FORBIDDEN,
            "Addon requires an active entitlement",
        ),
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to enable addon")
        }
    }
}

async fn disable_addon(
    State(service): State<Arc<AddonsService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(addon_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: DisableAddonRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.addon_id = addon_id;
    if req.addon_id.is_empty() {
        return validation_error_response(vec!["addon_id is required".to_string()]);
    }
    let auth_user = match authenticated(auth_user) {
        Ok(user) => user,
        Err(response) => return response,
    };
    if req.addon_id.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Addon ID is required");
    }
    if service
        .disable(auth_user.business_id, &req.addon_id)
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to disable addon");
    }
    json_response(
        StatusCode::OK,
        &DisableAddonResponse {
            message: "Addon disabled".to_string(),
        },
    )
}
