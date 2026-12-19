use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use super::{
    format_timestamp, read_body_bytes, require_authenticated, require_hr_permission,
    resolve_business, CoreService, HrConfigRecord,
};

#[derive(Serialize)]
struct HrConfigPayload {
    id: i64,
    company_name: String,
    fiscal_year_start_month: i32,
    default_currency: String,
    default_timezone: String,
    default_work_schedule_id: i64,
    overtime_enabled: bool,
    overtime_multiplier: f64,
    directory_enabled: bool,
    created_at: String,
    updated_at: String,
}

fn config_payload(config: &HrConfigRecord) -> HrConfigPayload {
    HrConfigPayload {
        id: config.id,
        company_name: config.company_name.clone(),
        fiscal_year_start_month: config.fiscal_year_start_month,
        default_currency: config.default_currency.clone(),
        default_timezone: config.default_timezone.clone(),
        default_work_schedule_id: config.default_work_schedule_id,
        overtime_enabled: config.overtime_enabled,
        overtime_multiplier: config.overtime_multiplier,
        directory_enabled: config.directory_enabled,
        created_at: format_timestamp(config.created_at),
        updated_at: format_timestamp(config.updated_at),
    }
}

#[derive(Serialize)]
struct ConfigResponse {
    config: HrConfigPayload,
}

#[derive(Debug, Default, Deserialize)]
struct UpsertHrConfigRequest {
    #[serde(default)]
    company_name: String,
    #[serde(default)]
    fiscal_year_start_month: i32,
    #[serde(default)]
    default_currency: String,
    #[serde(default)]
    default_timezone: String,
    #[serde(default)]
    default_work_schedule_id: i64,
    #[serde(default)]
    overtime_enabled: bool,
    #[serde(default)]
    overtime_multiplier: f64,
    #[serde(default)]
    directory_enabled: bool,
}

pub(super) async fn get_company_config(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    match service.get_hr_config(business_id).await {
        Ok(config) => json_response(
            StatusCode::OK,
            &ConfigResponse {
                config: config_payload(&config),
            },
        ),
        Err(crate::domain::CoreError::SetupNotComplete) => onekit_error_response(
            StatusCode::NOT_FOUND,
            "HR configuration not found. Please complete setup first.",
        ),
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to get HR config")
        }
    }
}

pub(super) async fn upsert_company_config(
    State(service): State<Arc<CoreService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpsertHrConfigRequest = match super::decode_legacy_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.company_name = req.company_name.trim().to_string();
    if req.company_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "company_name is required");
    }
    if let Err(response) = require_authenticated(&auth_user) {
        return response;
    }
    if let Err(response) = require_hr_permission(&auth_user, "hr:employees:manage") {
        return response;
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let config = HrConfigRecord {
        fiscal_year_start_month: req.fiscal_year_start_month,
        default_currency: req.default_currency,
        default_timezone: req.default_timezone,
        default_work_schedule_id: req.default_work_schedule_id,
        overtime_enabled: req.overtime_enabled,
        overtime_multiplier: req.overtime_multiplier,
        directory_enabled: req.directory_enabled,
        ..Default::default()
    };
    match service.upsert_hr_config(business_id, config).await {
        Ok(updated) => json_response(
            StatusCode::OK,
            &ConfigResponse {
                config: config_payload(&updated),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update HR config",
        ),
    }
}
