use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_ERP;
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::erp::brand::v1::types::{
    Brand, CreateBrandRequest, CreateBrandResponse, DeleteBrandRequest, DeleteBrandResponse,
    ListBrandsRequest, ListBrandsResponse, UpdateBrandBody, UpdateBrandRequest,
    UpdateBrandResponse,
};

use crate::application::BrandService;
use crate::domain::BrandInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BrandService>) -> Router {
    Router::new()
        .route("/erp/brand/v1/brands", get(list_brands).post(create_brand))
        .route(
            "/erp/brand/v1/brands/{id}",
            axum::routing::put(update_brand).delete(delete_brand),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn serialize_i64_string<S: serde::Serializer>(
    value: &i64,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct BrandOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    logo_url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(serialize_with = "serialize_i64_string")]
    product_count: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<Brand> for BrandOutput {
    fn from(brand: Brand) -> Self {
        Self {
            id: brand.id,
            owner_id: brand.owner_id,
            name: brand.name,
            logo_url: brand.logo_url,
            description: brand.description,
            product_count: brand.product_count,
            created_at: brand.created_at,
            updated_at: brand.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListBrandsOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    brands: Vec<BrandOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    limit: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    offset: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    total: i64,
}

impl From<ListBrandsResponse> for ListBrandsOutput {
    fn from(response: ListBrandsResponse) -> Self {
        Self {
            brands: response.brands.into_iter().map(BrandOutput::from).collect(),
            has_more: response.has_more,
            limit: response.limit,
            offset: response.offset,
            total: response.total,
        }
    }
}

#[derive(Serialize)]
struct CreateBrandOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    brand_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateBrandResponse> for CreateBrandOutput {
    fn from(response: CreateBrandResponse) -> Self {
        Self {
            brand_id: response.brand_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateBrandResponse> for MessageOutput {
    fn from(response: UpdateBrandResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<DeleteBrandResponse> for MessageOutput {
    fn from(response: DeleteBrandResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn brand_payload(brand: crate::domain::Brand) -> Brand {
    Brand {
        id: brand.id,
        owner_id: brand.owner_id,
        name: brand.name,
        logo_url: brand.logo_url,
        description: brand.description,
        product_count: brand.product_count,
        created_at: format_time(brand.created_at),
        updated_at: format_time(brand.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) {
        return Ok(T::default());
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Ok(T::default()),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
    }
}

fn decode_optional_boxed_body<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<Option<Box<T>>, Response> {
    if is_blank(bytes) {
        return Ok(None);
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(Some(Box::new(value))),
        Ok(None) => Ok(None),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
    }
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn resolve_business(service: &BrandService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn list_brands(
    State(service): State<Arc<BrandService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let limit = match parse_query_i64(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i64(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = ListBrandsRequest { limit, offset };
    let _ = req.validate();
    if !auth_user.has_app_permission(APP_ERP, "erp:products:view") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_brands_page(business_id, req.limit, req.offset)
        .await
    {
        Ok(page) => page,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list brands",
            )
        }
    };
    let brands = page
        .brands
        .into_iter()
        .map(brand_payload)
        .collect::<Vec<_>>();
    let has_more = page.offset + (brands.len() as i64) < page.total;
    let response = ListBrandsResponse {
        has_more,
        brands,
        limit: page.limit,
        offset: page.offset,
        total: page.total,
    };
    json_response(StatusCode::OK, &ListBrandsOutput::from(response))
}

async fn create_brand(
    State(service): State<Arc<BrandService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateBrandRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, "erp:products:create") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create_brand(
            business_id,
            &BrandInput {
                name: req.name.trim().to_string(),
                logo_url: req.logo_url,
                description: req.description,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create brand",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateBrandOutput::from(CreateBrandResponse {
            brand_id: id,
            message: "Brand created successfully".to_string(),
        }),
    )
}

async fn update_brand(
    State(service): State<Arc<BrandService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateBrandBody>> = match decode_optional_boxed_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateBrandRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body.name.is_empty() {
            body_violations.push("name is required");
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !auth_user.has_app_permission(APP_ERP, "erp:products:edit") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Brand body is required");
    };
    if service
        .update_brand(
            business_id,
            req.id,
            &BrandInput {
                name: body.name.trim().to_string(),
                logo_url: body.logo_url,
                description: body.description,
            },
        )
        .await
        .is_err()
    {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update brand");
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(UpdateBrandResponse {
            message: "Brand updated successfully".to_string(),
        }),
    )
}

async fn delete_brand(
    State(service): State<Arc<BrandService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteBrandRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if !auth_user.has_app_permission(APP_ERP, "erp:products:delete") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete_brand(business_id, req.id).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to delete brand");
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(DeleteBrandResponse {
            message: "Brand deleted successfully".to_string(),
        }),
    )
}
