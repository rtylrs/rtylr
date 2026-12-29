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
use voxie_contracts::contracts::erp::variant::v1::types::{
    CreateVariantRequest, CreateVariantResponse, DeleteVariantRequest, DeleteVariantResponse,
    ListVariantsRequest, ListVariantsResponse, UpdateVariantRequest, UpdateVariantResponse,
    Variant,
};

use crate::application::VariantService;
use crate::domain::{Variant as DomainVariant, VariantChange, VariantError, VariantInput};

#[cfg(test)]
mod tests;

const MAX_REQUEST_BODY_BYTES: usize = 8 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<VariantService>) -> Router {
    Router::new()
        .route(
            "/erp/variant/v1/variants",
            get(list_variants).post(create_variant),
        )
        .route(
            "/erp/variant/v1/variants/{id}",
            axum::routing::put(update_variant).delete(delete_variant),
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

fn serialize_option_i64_string<S: serde::Serializer>(
    value: &Option<i64>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(value) => serializer.serialize_str(&value.to_string()),
        None => serializer.serialize_none(),
    }
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_zero_f64(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize)]
struct VariantOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    business_id: i64,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_option_i64_string"
    )]
    product_id: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    sku: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    barcode: String,
    #[serde(skip_serializing_if = "is_zero_f64")]
    cost_price: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    sale_price: f64,
    #[serde(skip_serializing_if = "is_zero_f64")]
    stock_quantity: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    attributes: String,
    #[serde(skip_serializing_if = "is_false")]
    is_active: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<Variant> for VariantOutput {
    fn from(variant: Variant) -> Self {
        Self {
            id: variant.id,
            owner_id: variant.owner_id,
            business_id: variant.business_id,
            product_id: variant.product_id,
            name: variant.name,
            sku: variant.sku,
            barcode: variant.barcode,
            cost_price: variant.cost_price,
            sale_price: variant.sale_price,
            stock_quantity: variant.stock_quantity,
            attributes: variant.attributes,
            is_active: variant.is_active,
            created_at: variant.created_at,
            updated_at: variant.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListVariantsOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    variants: Vec<VariantOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    limit: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    offset: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    total: i64,
}

impl From<ListVariantsResponse> for ListVariantsOutput {
    fn from(response: ListVariantsResponse) -> Self {
        Self {
            variants: response
                .variants
                .into_iter()
                .map(VariantOutput::from)
                .collect(),
            has_more: response.has_more,
            limit: response.limit,
            offset: response.offset,
            total: response.total,
        }
    }
}

#[derive(Serialize)]
struct CreateVariantOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    variant_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateVariantResponse> for CreateVariantOutput {
    fn from(response: CreateVariantResponse) -> Self {
        Self {
            variant_id: response.variant_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateVariantResponse> for MessageOutput {
    fn from(response: UpdateVariantResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<DeleteVariantResponse> for MessageOutput {
    fn from(response: DeleteVariantResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn variant_payload(variant: DomainVariant) -> Variant {
    Variant {
        id: variant.id,
        owner_id: variant.owner_id,
        business_id: variant.business_id,
        product_id: Some(variant.product_id),
        name: variant.name,
        sku: variant.sku,
        barcode: variant.barcode,
        cost_price: variant.cost_price,
        sale_price: variant.sale_price,
        stock_quantity: variant.stock_quantity,
        attributes: variant.attributes,
        is_active: variant.is_active,
        created_at: format_time(variant.created_at),
        updated_at: format_time(variant.updated_at),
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

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn resolve_business(service: &VariantService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn list_variants(
    State(service): State<Arc<VariantService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let product_id = match parse_query_i64(raw_query.as_deref(), "product_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let limit = match parse_query_i64(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match parse_query_i64(raw_query.as_deref(), "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = ListVariantsRequest {
        product_id,
        limit,
        offset,
    };
    let _ = req.validate();
    if !auth_user.has_app_permission(APP_ERP, "erp:products:view") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_variants_page(business_id, req.product_id, req.limit, req.offset)
        .await
    {
        Ok(page) => page,
        Err(VariantError::ProductNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Product not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list variants",
            )
        }
    };
    let response = ListVariantsResponse {
        variants: page.items.into_iter().map(variant_payload).collect(),
        has_more: page.has_more,
        limit: page.limit,
        offset: page.offset,
        total: page.total,
    };
    json_response(StatusCode::OK, &ListVariantsOutput::from(response))
}

async fn create_variant(
    State(service): State<Arc<VariantService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateVariantRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.product_id {
        None => violations.push("product_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("product_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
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
        .create_variant(
            business_id,
            &VariantInput {
                product_id: req.product_id.unwrap_or(0),
                name: req.name.trim().to_string(),
                sku: req.sku,
                barcode: req.barcode,
                cost_price: req.cost_price,
                sale_price: req.sale_price,
                stock_quantity: req.stock_quantity,
                attributes: req.attributes,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(VariantError::ProductNotFound) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Product not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create variant",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateVariantOutput::from(CreateVariantResponse {
            variant_id: id,
            message: "Variant created successfully".to_string(),
        }),
    )
}

/// Decodes an edit. A field that is left out keeps its value, so a null is
/// refused rather than read as left out.
fn decode_update(bytes: &[u8]) -> Result<UpdateVariantRequest, Response> {
    let sent: serde_json::Value = decode_json(bytes)?;
    let has_null = sent
        .get("body")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|body| body.values().any(serde_json::Value::is_null));
    if has_null {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        ));
    }
    decode_json(bytes)
}

async fn update_variant(
    State(service): State<Arc<VariantService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req = match decode_update(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        if body
            .name
            .as_ref()
            .is_some_and(|name| name.trim().is_empty())
        {
            body_violations.push("name is required".to_string());
        }
        for (field, value) in [
            ("cost_price", body.cost_price),
            ("sale_price", body.sale_price),
            ("stock_quantity", body.stock_quantity),
        ] {
            if value.is_some_and(|value| value < 0.0) {
                body_violations.push(format!("{field} must be greater than or equal to 0"));
            }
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
        return onekit_error_response(StatusCode::BAD_REQUEST, "Variant body is required");
    };
    let body = *body;
    if let Err(error) = service
        .update_variant(
            business_id,
            req.id,
            &VariantChange {
                product_id: body.product_id,
                name: body.name.map(|name| name.trim().to_string()),
                sku: body.sku,
                barcode: body.barcode,
                cost_price: body.cost_price,
                sale_price: body.sale_price,
                stock_quantity: body.stock_quantity,
                attributes: body.attributes,
                is_active: body.is_active,
            },
        )
        .await
    {
        return match error {
            VariantError::ProductNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Product not found")
            }
            VariantError::NotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Variant not found")
            }
            _ => onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to update variant",
            ),
        };
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(UpdateVariantResponse {
            message: "Variant updated successfully".to_string(),
        }),
    )
}

async fn delete_variant(
    State(service): State<Arc<VariantService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteVariantRequest { id };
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
    match service.delete_variant(business_id, req.id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &MessageOutput::from(DeleteVariantResponse {
                message: "Variant deleted successfully".to_string(),
            }),
        ),
        Err(VariantError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Variant not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete variant",
        ),
    }
}
