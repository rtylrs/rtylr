use std::sync::Arc;

use axum::extract::{Query, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, onekit_error_response,
};
use onion_platform::pos_history::Who;
use onion_platform::posoperator::{SignIns, HEADER as TOKEN};
use voxie_contracts::contracts::hub::business::v1::types::{RegisterTypes, TabTerms};
use voxie_contracts::contracts::pos::settings::v1::types::GetRegisterTypesRequest;

use crate::application::PosSettingsService;
use crate::domain::{Author, SettingsError};

const MANAGE: &str = "hub:business:settings:manage";
const VIEW: &str = "hub:business:settings:view";

#[async_trait::async_trait]
pub trait RegisterAccess: SignIns {
    async fn authorize(
        &self,
        user: &AuthUser,
        location: i64,
        request: Request,
    ) -> Result<(), Response>;
}

pub(super) fn router(access: Arc<dyn RegisterAccess>) -> Router<Arc<PosSettingsService>> {
    Router::new()
        .route(
            "/pos/settings/v1/register-types",
            get(till).layer(Extension(access)),
        )
        .route("/hub/business/v1/register-types", get(read).put(save))
        .route(
            "/hub/business/v1/tab-terms",
            get(read_terms).put(save_terms),
        )
}

fn denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, "Permission denied")
}

pub(super) fn failure(error: SettingsError) -> Response {
    if error == SettingsError::InvalidRegisterTypes {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid Register type selection");
    }
    if error == SettingsError::InvalidTabTerms {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid tab terms");
    }
    if error == SettingsError::InvalidReviewers {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Choose up to 20 people of this business who can approve cash or expenses",
        );
    }
    if error == SettingsError::InvalidFlagLimits {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Invalid flag limits");
    }
    eprintln!("Failed to read or save POS Register settings: {error:?}");
    onekit_error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Failed to access Register settings",
    )
}

fn selection(ids: &[String]) -> Response {
    // The generated serializer drops empty vectors, but [] deliberately disables every type.
    json_response(StatusCode::OK, &serde_json::json!({"enabled_types": ids}))
}

async fn till(
    State(service): State<Arc<PosSettingsService>>,
    Extension(access): Extension<Arc<dyn RegisterAccess>>,
    Extension(user): Extension<AuthUser>,
    Query(query): Query<GetRegisterTypesRequest>,
    request: Request,
) -> Result<Response, Response> {
    let business = super::business_id_from_auth(&user)?;
    let location = query.location_id;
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
    let ids = service.register_types(business).await.map_err(failure)?;
    Ok(selection(&ids))
}

pub(super) fn dash_business(
    user: &AuthUser,
    request: &Request,
    write: bool,
) -> Result<i64, Response> {
    let business = super::business_id_from_auth(user)?;
    if request.headers().contains_key(TOKEN)
        || first_query_value(request.uri().query(), "location_id").is_some()
        || !(user.has_dashboard_permission(MANAGE)
            || (!write && user.has_dashboard_permission(VIEW)))
    {
        return Err(denied());
    }
    Ok(business)
}

pub(super) fn dash_author(user: &AuthUser) -> Author {
    Author {
        who: Who::account(user.user_id),
        terminal: None,
    }
}

async fn read(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, false)?;
    let ids = service.register_types(business).await.map_err(failure)?;
    Ok(selection(&ids))
}

async fn save(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, true)?;
    // The generated decoder defaults a missing list to [], which would erase a selection.
    let body = contract_body::<serde_json::Value>(request).await?;
    if !body["enabled_types"].is_array() {
        return Err(failure(SettingsError::InvalidRegisterTypes));
    }
    let RegisterTypes { enabled_types } =
        serde_json::from_value(body).map_err(|_| failure(SettingsError::InvalidRegisterTypes))?;
    service
        .save_register_types(business, dash_author(&user), &enabled_types)
        .await
        .map_err(failure)?;
    Ok(selection(&enabled_types))
}

fn terms(days: u16) -> Response {
    json_response(
        StatusCode::OK,
        &TabTerms {
            term_days: Some(days.into()),
        },
    )
}

async fn read_terms(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, false)?;
    let days = service.tab_term_days(business).await.map_err(failure)?;
    Ok(terms(days))
}

async fn save_terms(
    State(service): State<Arc<PosSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let business = dash_business(&user, &request, true)?;
    let invalid = || failure(SettingsError::InvalidTabTerms);
    let body = contract_body::<serde_json::Value>(request).await?;
    if !body.is_object() {
        return Err(invalid());
    }
    let input: TabTerms = serde_json::from_value(body).map_err(|_| invalid())?;
    input.validate().map_err(|_| invalid())?;
    let days = u16::try_from(input.term_days.ok_or_else(invalid)?).map_err(|_| invalid())?;
    service
        .save_tab_term_days(business, dash_author(&user), days)
        .await
        .map_err(failure)?;
    Ok(terms(days))
}

#[cfg(test)]
pub(super) mod tests;
