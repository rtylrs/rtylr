use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use onion_platform::json::GoFloat;
use serde::{Deserialize, Serialize};

use crate::application::StoreProductsService;
use crate::domain::{StoreProduct, StoreProductError, StoreProductInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreProductsService>) -> Router {
    Router::new()
        .route(
            "/store/products",
            get(list_products)
                .post(create_product)
                .put(update_product)
                .delete(delete_product),
        )
        .with_state(service)
}

#[derive(Serialize)]
struct ProductPayload {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(rename = "OwnerID")]
    owner_id: i64,
    #[serde(rename = "BusinessID")]
    business_id: i64,
    #[serde(rename = "ProductID")]
    product_id: i64,
    #[serde(rename = "Title")]
    title: String,
    #[serde(rename = "Slug")]
    slug: String,
    #[serde(rename = "Description")]
    description: String,
    #[serde(rename = "Images")]
    images: String,
    #[serde(rename = "Price")]
    price: GoFloat,
    #[serde(rename = "CompareAtPrice")]
    compare_at_price: GoFloat,
    #[serde(rename = "IsPublished")]
    is_published: bool,
    #[serde(rename = "SortOrder")]
    sort_order: i64,
    #[serde(rename = "CreatedAt")]
    created_at: String,
    #[serde(rename = "UpdatedAt")]
    updated_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    products: Vec<ProductPayload>,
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
    product_id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    images: String,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    compare_at_price: f64,
    #[serde(default)]
    is_published: bool,
    #[serde(default)]
    sort_order: i64,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    product_id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    images: String,
    #[serde(default)]
    price: f64,
    #[serde(default)]
    compare_at_price: f64,
    #[serde(default)]
    is_published: bool,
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

fn product_payload(product: StoreProduct) -> ProductPayload {
    ProductPayload {
        id: product.id,
        owner_id: product.owner_id,
        business_id: product.business_id,
        product_id: product.product_id,
        title: product.title,
        slug: product.slug,
        description: product.description,
        images: product.images,
        price: GoFloat(product.price),
        compare_at_price: GoFloat(product.compare_at_price),
        is_published: product.is_published,
        sort_order: product.sort_order,
        created_at: format_time(product.created_at),
        updated_at: format_time(product.updated_at),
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
    service: &StoreProductsService,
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

fn invalid_price_message() -> &'static str {
    "invalid price: monetary values cannot be negative"
}

async fn list_products(
    State(service): State<Arc<StoreProductsService>>,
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
                "Failed to list store products",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            products: items.into_iter().map(product_payload).collect(),
        },
    )
}

async fn create_product(
    State(service): State<Arc<StoreProductsService>>,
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
    if req.title.trim().is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Title is required");
    }
    if req.price < 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Price cannot be negative");
    }
    if req.compare_at_price < 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Compare-at price cannot be negative",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = StoreProductInput {
        product_id: req.product_id,
        title: req.title,
        slug: req.slug,
        description: req.description,
        images: req.images,
        price: req.price,
        compare_at_price: req.compare_at_price,
        is_published: req.is_published,
        sort_order: req.sort_order,
    };
    let id = match service.create(auth_user.user_id, business_id, &input).await {
        Ok(id) => id,
        Err(StoreProductError::InvalidPrice) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, invalid_price_message())
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create store product",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Store product created successfully".to_string(),
        },
    )
}

async fn update_product(
    State(service): State<Arc<StoreProductsService>>,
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
    if req.price < 0.0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Price cannot be negative");
    }
    if req.compare_at_price < 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Compare-at price cannot be negative",
        );
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = StoreProductInput {
        product_id: req.product_id,
        title: req.title,
        slug: req.slug,
        description: req.description,
        images: req.images,
        price: req.price,
        compare_at_price: req.compare_at_price,
        is_published: req.is_published,
        sort_order: req.sort_order,
    };
    if let Err(error) = service.update(business_id, req.id, &input).await {
        return match error {
            StoreProductError::InvalidPrice => {
                onekit_error_response(StatusCode::BAD_REQUEST, invalid_price_message())
            }
            StoreProductError::NotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Store product not found")
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update store product",
            ),
        };
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Store product updated successfully".to_string(),
        },
    )
}

async fn delete_product(
    State(service): State<Arc<StoreProductsService>>,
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
            "Failed to delete store product",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteResponse {
            message: "Store product deleted successfully".to_string(),
        },
    )
}
