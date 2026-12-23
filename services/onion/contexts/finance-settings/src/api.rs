use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_FINANCE;
use onion_platform::http::{
    contract_body, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::finance::settings::v1::types as dto;

use crate::application::FinanceSettingsService;
use crate::domain::{FinanceSettings, SettingsError, SettingsInput};

pub const MANAGE_PERMISSION: &str = "finance:settings:manage";
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<FinanceSettingsService>) -> Router {
    Router::new()
        .route(
            "/finance/settings/v1/settings",
            get(get_settings).put(update_settings),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

async fn caller_business(
    service: &FinanceSettingsService,
    user: &AuthUser,
    manage: bool,
) -> Result<i64, Response> {
    let allowed = if manage {
        user.has_app_permission(APP_FINANCE, MANAGE_PERMISSION)
    } else {
        user.has_app_access(APP_FINANCE)
    };
    if user.user_id <= 0 || !allowed {
        return Err(permission_denied());
    }
    service
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn to_dto(settings: FinanceSettings) -> dto::FinanceSettings {
    let saved = settings.saved();
    dto::FinanceSettings {
        company_name: settings.company_name,
        billing_email: settings.billing_email,
        brand_color: settings.brand_color,
        invoice_prefix: settings.invoice_prefix,
        invoice_notes: settings.invoice_notes,
        currency: settings.currency,
        default_tax_rate: settings.default_tax_rate,
        saved,
        updated_at: settings.updated_at,
    }
}

fn respond(result: Result<FinanceSettings, SettingsError>, failure: &str) -> Response {
    match result {
        Ok(settings) => json_response(StatusCode::OK, &to_dto(settings)),
        Err(SettingsError::Invalid(message)) => validation_error_response(vec![message.into()]),
        Err(SettingsError::NoBusiness) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Business not found")
        }
        Err(SettingsError::Storage(_)) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, failure)
        }
    }
}

async fn get_settings(
    State(service): State<Arc<FinanceSettingsService>>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    let business_id = match caller_business(&service, &user, false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    respond(
        service.settings(business_id).await,
        "Failed to load Finance settings",
    )
}

async fn update_settings(
    State(service): State<Arc<FinanceSettingsService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let business_id = match caller_business(&service, &user, true).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req: dto::UpdateFinanceSettingsRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(error) = req.validate() {
        return validation_error_response(vec![error.to_string()]);
    }
    let input = SettingsInput {
        company_name: req.company_name,
        billing_email: req.billing_email,
        brand_color: req.brand_color,
        invoice_prefix: req.invoice_prefix,
        invoice_notes: req.invoice_notes,
    };
    respond(
        service.save(business_id, user.user_id, input).await,
        "Failed to save Finance settings",
    )
}

#[cfg(test)]
mod tests;
