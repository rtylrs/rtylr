use std::sync::Arc;

use axum::extract::{Query, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{contract_body, json_response, onekit_error_response};
use voxie_contracts::contracts::pos::settings::v1::types::{
    GetRegisterTypesRequest, RegisterTypes,
};

use crate::application::PosSettingsService;
use crate::domain::SettingsError;

const TOKEN: &str = "x-pos-operator-token";
const MANAGE: &str = "hub:business:settings:manage";
const VIEW: &str = "hub:business:settings:view";

#[async_trait::async_trait]
pub trait RegisterAccess: Send + Sync {
    async fn authorize(
        &self,
        user: &AuthUser,
        location: i64,
        request: Request,
    ) -> Result<(), Response>;
}

pub(super) fn router(access: Arc<dyn RegisterAccess>) -> Router<Arc<PosSettingsService>> {
    Router::new()
        .route("/pos/settings/v1/register-types", get(read).put(save))
        .layer(Extension(access))
}

fn denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, "Permission denied")
}

fn failure(error: SettingsError) -> Response {
    if error == SettingsError::InvalidRegisterTypes {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid Register type selection");
    }
    eprintln!("Failed to read or save POS Register types: {error:?}");
    onekit_error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Failed to access Register settings",
    )
}

fn selection(ids: &[String]) -> Response {
    // The generated serializer drops empty vectors, but [] deliberately disables every type.
    json_response(StatusCode::OK, &serde_json::json!({"enabled_types": ids}))
}

async fn read(
    State(service): State<Arc<PosSettingsService>>,
    Extension(access): Extension<Arc<dyn RegisterAccess>>,
    Extension(user): Extension<AuthUser>,
    Query(query): Query<GetRegisterTypesRequest>,
    request: Request,
) -> Result<Response, Response> {
    let business = super::business_id_from_auth(&user)?;
    if let Some(location) = query.location_id {
        if location <= 0 {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Invalid location_id",
            ));
        }
        // Without an operator token the shared Register gate falls back to the device user.
        let mut tokens = request.headers().get_all(TOKEN).iter();
        if !tokens
            .next()
            .and_then(|value| value.to_str().ok())
            .is_some_and(|token| !token.trim().is_empty())
            || tokens.next().is_some()
        {
            return Err(denied());
        }
        access.authorize(&user, location, request).await?;
    } else if request.headers().contains_key(TOKEN)
        || !(user.has_dashboard_permission(VIEW) || user.has_dashboard_permission(MANAGE))
    {
        return Err(denied());
    }
    let ids = service.register_types(business).await.map_err(failure)?;
    Ok(selection(&ids))
}

async fn save(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    Query(query): Query<GetRegisterTypesRequest>,
    request: Request,
) -> Result<Response, Response> {
    let business = super::business_id_from_auth(&user)?;
    if query.location_id.is_some()
        || request.headers().contains_key(TOKEN)
        || !user.has_dashboard_permission(MANAGE)
    {
        return Err(denied());
    }
    // The generated decoder defaults a missing list to [], which would erase a selection.
    let body = contract_body::<serde_json::Value>(request).await?;
    if !body["enabled_types"].is_array() {
        return Err(failure(SettingsError::InvalidRegisterTypes));
    }
    let RegisterTypes { enabled_types } =
        serde_json::from_value(body).map_err(|_| failure(SettingsError::InvalidRegisterTypes))?;
    service
        .save_register_types(business, &enabled_types)
        .await
        .map_err(failure)?;
    Ok(selection(&enabled_types))
}

#[cfg(test)]
mod tests;
