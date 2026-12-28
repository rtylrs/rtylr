mod flags;
mod register_types;
pub use register_types::RegisterAccess;

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use onion_platform::posoperator::token_from;
use voxie_contracts::contracts::pos::settings::v1::types::{
    GetPOSSettingsResponse, POSBusinessSettings, POSFeatureSettings, UpdatePOSSettingsRequest,
    UpdatePOSSettingsResponse,
};

use crate::application::{PosSettingsService, ReviewerDirectory};
use crate::domain::{
    normalize_profile, normalize_theme, Author, FeatureSettings, Settings, UpdateSettingsInput,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(
    service: Arc<PosSettingsService>,
    access: Arc<dyn RegisterAccess>,
    reviewers: Arc<dyn ReviewerDirectory>,
) -> Router {
    Router::new()
        .route(
            "/pos/settings/v1/settings",
            get(get_pos_settings)
                .put(update_pos_settings)
                .layer(Extension(access.clone())),
        )
        .merge(register_types::router(access))
        .merge(flags::router(reviewers))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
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

fn business_id_from_auth(auth_user: &AuthUser) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        ));
    }
    if auth_user.business_id == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Business context is required",
        ));
    }
    Ok(auth_user.business_id)
}

fn features_to_contract(features: FeatureSettings) -> POSFeatureSettings {
    POSFeatureSettings {
        tables: features.tables,
        kitchen_display: features.kitchen_display,
        modifiers: features.modifiers,
        combos: features.combos,
        tips: features.tips,
        gift_cards: features.gift_cards,
        customers: features.customers,
        inventory: features.inventory,
        cash_drawer: features.cash_drawer,
    }
}

fn features_from_contract(features: &POSFeatureSettings) -> FeatureSettings {
    FeatureSettings {
        tables: features.tables,
        kitchen_display: features.kitchen_display,
        modifiers: features.modifiers,
        combos: features.combos,
        tips: features.tips,
        gift_cards: features.gift_cards,
        customers: features.customers,
        inventory: features.inventory,
        cash_drawer: features.cash_drawer,
    }
}

fn settings_to_contract(settings: Settings) -> POSBusinessSettings {
    POSBusinessSettings {
        id: settings.id,
        business_id: settings.business_id,
        business_profile: settings.profile,
        theme: settings.theme,
        features: Some(Box::new(features_to_contract(settings.features))),
        receipt_footer: settings.receipt_footer,
        created_at: format_time(settings.created_at),
        updated_at: format_time(settings.updated_at),
    }
}

async fn get_pos_settings(
    State(service): State<Arc<PosSettingsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match business_id_from_auth(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_settings(business_id).await {
        Ok(settings) => json_response(
            StatusCode::OK,
            &GetPOSSettingsResponse {
                settings: Some(Box::new(settings_to_contract(settings))),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get POS settings",
        ),
    }
}

/// The PIN employee when the till sends their sign-in, else the account.
async fn author(
    access: &dyn RegisterAccess,
    user: &AuthUser,
    token: String,
) -> sqlx::Result<Author> {
    let (who, sign_in) = access.who(&token, user.business_id, user.user_id).await?;
    Ok(Author {
        who,
        terminal: sign_in.and_then(|s| s.terminal),
    })
}

async fn update_pos_settings(
    State(service): State<Arc<PosSettingsService>>,
    Extension(access): Extension<Arc<dyn RegisterAccess>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let business_id = match business_id_from_auth(&auth_user) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let token = token_from(request.extensions());
    let author = match author(access.as_ref(), &auth_user, token).await {
        Ok(author) => author,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to check PIN sign-in",
            )
        }
    };
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdatePOSSettingsRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if !req.business_profile.is_empty()
        && normalize_profile(&req.business_profile) != req.business_profile
    {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Unsupported POS business profile");
    }
    if !req.theme.is_empty() && normalize_theme(&req.theme) != req.theme {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Unsupported POS theme");
    }
    let existing = match service.get_settings(business_id).await {
        Ok(settings) => settings,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get existing POS settings",
            )
        }
    };
    let profile = if !req.business_profile.is_empty() {
        req.business_profile.clone()
    } else {
        existing.profile.clone()
    };
    let theme = if !req.theme.is_empty() {
        req.theme.clone()
    } else {
        existing.theme.clone()
    };
    let mut features = existing.features;
    let mut has_features = req.features.is_some();
    if !req.business_profile.is_empty() && req.features.is_none() {
        features = crate::domain::default_features(&normalize_profile(&profile));
        has_features = true;
    }
    if let Some(request_features) = &req.features {
        features = features_from_contract(request_features);
    }
    let receipt_footer = if !req.receipt_footer.is_empty() {
        req.receipt_footer.clone()
    } else {
        existing.receipt_footer.clone()
    };
    match service
        .update_settings(
            UpdateSettingsInput {
                business_id,
                profile,
                theme,
                features,
                has_features,
                receipt_footer,
            },
            author,
        )
        .await
    {
        Ok(settings) => json_response(
            StatusCode::OK,
            &UpdatePOSSettingsResponse {
                settings: Some(Box::new(settings_to_contract(settings))),
                message: "POS settings updated successfully".to_string(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update POS settings",
        ),
    }
}
