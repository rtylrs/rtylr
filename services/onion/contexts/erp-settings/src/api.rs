use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::erp::settings::v1::types::{
    ErpBusinessSettings, GetErpSettingsResponse, UpdateErpSettingsRequest,
    UpdateErpSettingsResponse,
};

use crate::application::ErpSettingsService;
use crate::domain::SettingsInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<ErpSettingsService>) -> Router {
    Router::new()
        .route(
            "/erp/settings/v1/settings",
            get(get_erp_settings).put(update_erp_settings),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn settings_payload(settings: crate::domain::Settings) -> ErpBusinessSettings {
    ErpBusinessSettings {
        id: settings.id,
        business_id: settings.business_id,
        currency: settings.currency,
        tax_rate: Some(settings.tax_rate),
        low_stock_threshold: Some(settings.low_stock_threshold),
        default_warehouse_id: Some(settings.default_warehouse_id),
        notify_on_low_stock: settings.notify_on_low_stock,
        notify_on_expiry: settings.notify_on_expiry,
        created_at: format_time(settings.created_at),
        updated_at: format_time(settings.updated_at),
    }
}

async fn get_erp_settings(
    State(service): State<Arc<ErpSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if auth_user.user_id == 0 || !auth_user.has_app_permission("erp", "erp:settings:view") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let settings = match service.get_settings(business_id).await {
        Ok(settings) => settings,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get ERP settings",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetErpSettingsResponse {
            settings: Some(Box::new(settings_payload(settings))),
        },
    )
}

fn validate_update(req: &UpdateErpSettingsRequest) -> Vec<String> {
    let mut violations = Vec::new();
    if req.currency.is_empty() {
        violations.push("currency is required".to_string());
    }
    match req.tax_rate {
        None => violations.push("tax_rate is required".to_string()),
        Some(value) => {
            if value < 0.0 {
                violations.push("tax_rate must be greater than or equal to 0".to_string());
            }
            if value > 100.0 {
                violations.push("tax_rate must be less than or equal to 100".to_string());
            }
        }
    }
    match req.low_stock_threshold {
        None => violations.push("low_stock_threshold is required".to_string()),
        Some(value) => {
            if value < 0.0 {
                violations
                    .push("low_stock_threshold must be greater than or equal to 0".to_string());
            }
        }
    }
    match req.default_warehouse_id {
        None => violations.push("default_warehouse_id is required".to_string()),
        Some(value) => {
            if value <= 0 {
                violations.push("default_warehouse_id must be greater than 0".to_string());
            }
        }
    }
    violations
}

async fn update_erp_settings(
    State(service): State<Arc<ErpSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let req: UpdateErpSettingsRequest = match trimmed {
        None => UpdateErpSettingsRequest::default(),
        Some(start) if &bytes[start..] == b"null" => UpdateErpSettingsRequest::default(),
        Some(_) => match serde_json::from_slice::<UpdateErpSettingsRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    let violations = validate_update(&req);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if auth_user.user_id == 0 || !auth_user.has_app_permission("erp", "erp:settings:manage") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let settings = match service
        .update_settings(&SettingsInput {
            business_id,
            currency: req.currency,
            tax_rate: req.tax_rate.unwrap_or(0.0),
            low_stock_threshold: req.low_stock_threshold.unwrap_or(0.0),
            default_warehouse_id: req.default_warehouse_id.unwrap_or(0),
            notify_on_low_stock: req.notify_on_low_stock,
            notify_on_expiry: req.notify_on_expiry,
        })
        .await
    {
        Ok(settings) => settings,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update ERP settings",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &UpdateErpSettingsResponse {
            settings: Some(Box::new(settings_payload(settings))),
            message: "ERP settings updated successfully".to_string(),
        },
    )
}
