use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_MENU;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::StoreThemesService;
use crate::domain::{Theme, ThemeInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreThemesService>) -> Router {
    Router::new()
        .route(
            "/store/themes",
            get(list_themes).post(create_theme).put(update_theme),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct ThemePayload {
    id: i64,
    owner_id: i64,
    business_id: i64,
    name: String,
    primary_color: String,
    font: String,
    header_style: String,
    footer_style: String,
    custom_css: String,
    created_at: String,
    updated_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    themes: Vec<ThemePayload>,
}

#[derive(Serialize)]
struct CreateResponse {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct UpdateResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    primary_color: String,
    #[serde(default)]
    font: String,
    #[serde(default)]
    header_style: String,
    #[serde(default)]
    footer_style: String,
    #[serde(default)]
    custom_css: String,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    primary_color: String,
    #[serde(default)]
    font: String,
    #[serde(default)]
    header_style: String,
    #[serde(default)]
    footer_style: String,
    #[serde(default)]
    custom_css: String,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn theme_payload(theme: Theme) -> ThemePayload {
    ThemePayload {
        id: theme.id,
        owner_id: theme.owner_id,
        business_id: theme.business_id,
        name: theme.name,
        primary_color: theme.primary_color,
        font: theme.font,
        header_style: theme.header_style,
        footer_style: theme.footer_style,
        custom_css: theme.custom_css,
        created_at: format_time(theme.created_at),
        updated_at: format_time(theme.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| {
            onekit_error_response(StatusCode::REQUEST_ENTITY_TOO_LARGE, "Request too large")
        })
}

fn decode_legacy_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let Some(start) = trimmed else {
        return Ok(T::default());
    };
    if &bytes[start..] == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

async fn resolve_business(
    service: &StoreThemesService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_themes(
    State(service): State<Arc<StoreThemesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if !auth_user.has_app_permission(APP_MENU, "menu:branding:edit")
        && !auth_user.has_app_permission(APP_MENU, "menu:menus:view")
    {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list themes",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            themes: items.into_iter().map(theme_payload).collect(),
        },
    )
}

async fn create_theme(
    State(service): State<Arc<StoreThemesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if !auth_user.has_app_permission(APP_MENU, "menu:branding:edit") {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            auth_user.user_id,
            business_id,
            &ThemeInput {
                name: req.name,
                primary_color: req.primary_color,
                font: req.font,
                header_style: req.header_style,
                footer_style: req.footer_style,
                custom_css: req.custom_css,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create theme",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Theme created".to_string(),
        },
    )
}

async fn update_theme(
    State(service): State<Arc<StoreThemesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if !auth_user.has_app_permission(APP_MENU, "menu:branding:edit") {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service
        .update(
            business_id,
            req.id,
            &ThemeInput {
                name: req.name,
                primary_color: req.primary_color,
                font: req.font,
                header_style: req.header_style,
                footer_style: req.footer_style,
                custom_css: req.custom_css,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update theme");
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Theme updated".to_string(),
        },
    )
}
