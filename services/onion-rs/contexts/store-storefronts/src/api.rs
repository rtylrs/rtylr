use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::StorefrontsService;
use crate::domain::{Storefront, StorefrontError, StorefrontInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StorefrontsService>) -> Router {
    Router::new()
        .route(
            "/store/sites",
            get(list_sites).post(create_site).put(update_site),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct SitePayload {
    id: i64,
    owner_id: i64,
    business_id: i64,
    name: String,
    domain: String,
    logo_url: String,
    theme_id: i64,
    is_published: bool,
    created_at: String,
    updated_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    sites: Vec<SitePayload>,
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
    domain: String,
    #[serde(default)]
    logo_url: String,
    #[serde(default)]
    theme_id: i64,
    #[serde(default)]
    is_published: bool,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    logo_url: String,
    #[serde(default)]
    theme_id: i64,
    #[serde(default)]
    is_published: bool,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn site_payload(site: Storefront) -> SitePayload {
    SitePayload {
        id: site.id,
        owner_id: site.owner_id,
        business_id: site.business_id,
        name: site.name,
        domain: site.domain,
        logo_url: site.logo_url,
        theme_id: site.theme_id,
        is_published: site.is_published,
        created_at: format_time(site.created_at),
        updated_at: format_time(site.updated_at),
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
    service: &StorefrontsService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_sites(
    State(service): State<Arc<StorefrontsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list sites")
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            sites: items.into_iter().map(site_payload).collect(),
        },
    )
}

async fn create_site(
    State(service): State<Arc<StorefrontsService>>,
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
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            auth_user.user_id,
            business_id,
            &StorefrontInput {
                name: req.name,
                domain: req.domain,
                logo_url: req.logo_url,
                theme_id: req.theme_id,
                is_published: req.is_published,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(StorefrontError::ThemeNotFound) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "theme not found for this owner")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create site",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Site created successfully".to_string(),
        },
    )
}

async fn update_site(
    State(service): State<Arc<StorefrontsService>>,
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
    if req.name.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service
        .update(
            business_id,
            req.id,
            &StorefrontInput {
                name: req.name,
                domain: req.domain,
                logo_url: req.logo_url,
                theme_id: req.theme_id,
                is_published: req.is_published,
            },
        )
        .await
    {
        return match error {
            StorefrontError::ThemeNotFound => {
                onekit_error_response(StatusCode::BAD_REQUEST, "theme not found for this owner")
            }
            _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update site"),
        };
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Site updated successfully".to_string(),
        },
    )
}
