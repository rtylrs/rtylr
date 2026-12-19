use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use serde::{Deserialize, Serialize};

use crate::application::StoreCategoriesService;
use crate::domain::{StoreCategory, StoreCategoryError, StoreCategoryInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreCategoriesService>) -> Router {
    Router::new()
        .route(
            "/store/categories",
            get(list_categories)
                .post(create_category)
                .put(update_category)
                .delete(delete_category),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct CategoryPayload {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(rename = "OwnerID")]
    owner_id: i64,
    #[serde(rename = "BusinessID")]
    business_id: i64,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Slug")]
    slug: String,
    #[serde(rename = "Description")]
    description: String,
    #[serde(rename = "ImageURL")]
    image_url: String,
    #[serde(rename = "ParentID")]
    parent_id: i64,
    #[serde(rename = "SortOrder")]
    sort_order: i64,
    #[serde(rename = "CreatedAt")]
    created_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    categories: Vec<CategoryPayload>,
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

#[derive(Serialize)]
struct DeleteResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    image_url: String,
    #[serde(default)]
    parent_id: i64,
    #[serde(default)]
    sort_order: i64,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    image_url: String,
    #[serde(default)]
    parent_id: i64,
    #[serde(default)]
    sort_order: i64,
}

#[derive(Deserialize, Default)]
struct DeleteRequest {
    #[serde(default)]
    id: i64,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => format_rfc3339_nano(time.and_utc()),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn category_payload(category: StoreCategory) -> CategoryPayload {
    CategoryPayload {
        id: category.id,
        owner_id: category.owner_id,
        business_id: category.business_id,
        name: category.name,
        slug: category.slug,
        description: category.description,
        image_url: category.image_url,
        parent_id: category.parent_id,
        sort_order: category.sort_order,
        created_at: format_time(category.created_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large"))
}

fn has_json_body(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .any(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_legacy_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let Some(start) = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    else {
        return Ok(T::default());
    };
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        .unwrap_or(start);
    if &bytes[start..=end] == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

async fn resolve_business(
    service: &StoreCategoriesService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn query_id(raw_query: Option<&str>) -> Result<i64, Response> {
    let Some(value) = first_query_value(raw_query, "id") else {
        return Ok(0);
    };
    value.parse::<i64>().map_err(|error| {
        use std::num::IntErrorKind;
        let reason = match error.kind() {
            IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => "value out of range",
            _ => "invalid syntax",
        };
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!(
                "invalid query parameter \"id\": strconv.ParseInt: parsing {value:?}: {reason}"
            ),
        )
    })
}

async fn list_categories(
    State(service): State<Arc<StoreCategoriesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list store categories",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            categories: items.into_iter().map(category_payload).collect(),
        },
    )
}

async fn create_category(
    State(service): State<Arc<StoreCategoriesService>>,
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
    let input = StoreCategoryInput {
        name: req.name,
        slug: req.slug,
        description: req.description,
        image_url: req.image_url,
        parent_id: req.parent_id,
        sort_order: req.sort_order,
    };
    let id = match service.create(auth_user.user_id, business_id, &input).await {
        Ok(id) => id,
        Err(StoreCategoryError::ParentNotFound) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, "Parent category not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create store category",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Store category created successfully".to_string(),
        },
    )
}

async fn update_category(
    State(service): State<Arc<StoreCategoriesService>>,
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
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = StoreCategoryInput {
        name: req.name,
        slug: req.slug,
        description: req.description,
        image_url: req.image_url,
        parent_id: req.parent_id,
        sort_order: req.sort_order,
    };
    if let Err(error) = service.update(business_id, req.id, &input).await {
        return match error {
            StoreCategoryError::ParentNotFound => {
                onekit_error_response(StatusCode::BAD_REQUEST, "Parent category not found")
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update store category",
            ),
        };
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Store category updated successfully".to_string(),
        },
    )
}

async fn delete_category(
    State(service): State<Arc<StoreCategoriesService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: DeleteRequest = if has_json_body(&bytes) {
        match decode_legacy_body(&bytes) {
            Ok(value) => value,
            Err(response) => return response,
        }
    } else {
        match query_id(raw_query.as_deref()) {
            Ok(id) => DeleteRequest { id },
            Err(response) => return response,
        }
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete(business_id, req.id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete store category",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteResponse {
            message: "Store category deleted successfully".to_string(),
        },
    )
}
