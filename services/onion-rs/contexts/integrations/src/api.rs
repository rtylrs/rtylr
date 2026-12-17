use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::hub::integration::v1::types::{
    ConnectIntegrationRequest, ConnectIntegrationResponse, DisconnectIntegrationRequest,
    DisconnectIntegrationResponse, Integration, ListIntegrationsRequest, ListIntegrationsResponse,
};

use crate::application::{redact_config, IntegrationsService};
use crate::domain::IntegrationError;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<IntegrationsService>) -> Router {
    Router::new()
        .route("/hub/integration/v1/integrations", get(list_integrations))
        .route(
            "/hub/integration/v1/integrations/connect",
            axum::routing::post(connect_integration),
        )
        .route(
            "/hub/integration/v1/integrations/disconnect",
            axum::routing::post(disconnect_integration),
        )
        .with_state(service)
}

fn format_time_optional(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn format_time_always(value: Option<chrono::NaiveDateTime>) -> String {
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
    service: &IntegrationsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn config_for(auth_user: &AuthUser, config: &[u8]) -> Vec<u8> {
    if !auth_user.is_business_admin() {
        return Vec::new();
    }
    redact_config(config)
}

async fn list_integrations(
    State(service): State<Arc<IntegrationsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListIntegrationsRequest::default();
    if auth_user.user_id == 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let integrations = match service.list(business_id).await {
        Ok(integrations) => integrations,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list integrations",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListIntegrationsResponse {
            integrations: integrations
                .into_iter()
                .map(|integration| Integration {
                    id: integration.id,
                    provider: integration.provider,
                    status: integration.status,
                    config: config_for(&auth_user, &integration.config),
                    connected_at: format_time_optional(integration.connected_at),
                    created_at: format_time_always(integration.created_at),
                })
                .collect(),
        },
    )
}

async fn connect_integration(
    State(service): State<Arc<IntegrationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ConnectIntegrationRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.provider.is_empty() {
        return validation_error_response(vec!["provider is required".to_string()]);
    }
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let provider = req.provider.trim().to_string();
    if provider.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Provider is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service.connect(business_id, &provider, req.config).await {
        Ok(id) => id,
        Err(IntegrationError::InvalidProvider) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "unsupported integration provider",
            )
        }
        Err(IntegrationError::InvalidConfig) => {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "integration config must be a JSON object",
            )
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to connect integration",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ConnectIntegrationResponse {
            id,
            message: "Integration connected".to_string(),
        },
    )
}

async fn disconnect_integration(
    State(service): State<Arc<IntegrationsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: DisconnectIntegrationRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    match req.id {
        None => return validation_error_response(vec!["id is required".to_string()]),
        Some(value) if value <= 0 => {
            return validation_error_response(vec!["id must be greater than 0".to_string()])
        }
        Some(_) => {}
    }
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let id = req.id.unwrap_or(0);
    if id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Integration id is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.disconnect(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DisconnectIntegrationResponse {
                message: "Integration disconnected".to_string(),
            },
        ),
        Err(IntegrationError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Integration not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to disconnect integration",
        ),
    }
}
