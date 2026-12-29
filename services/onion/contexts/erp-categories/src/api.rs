use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::{APP_ERP, APP_MENU};
use onion_platform::http::{
    json_response, onekit_error_response, parse_query_i64, validation_error_response,
};
use serde::Serialize;
use voxie_contracts::contracts::erp::category::v1::types::{
    Category, CreateCategoryRequest, CreateCategoryResponse, DeleteCategoryRequest,
    DeleteCategoryResponse, ListCategoriesRequest, ListCategoriesResponse, ReorderCategoriesBody,
    ReorderCategoriesResponse, UpdateCategoryBody, UpdateCategoryRequest, UpdateCategoryResponse,
};

use crate::application::{CategoryService, CategoryWriteError};
use crate::domain::CategoryInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
/// The width of erp_categories.name.
const MAX_NAME_CHARS: usize = 255;
/// The size of the TEXT description column, in bytes.
const MAX_DESCRIPTION_BYTES: usize = 65_535;
/// More ids than any business has categories: the request is refused unread.
const MAX_REORDER_IDS: usize = 10_000;

pub fn router(service: Arc<CategoryService>) -> Router {
    Router::new()
        .route(
            "/erp/category/v1/categories",
            get(list_categories).post(create_category),
        )
        .route(
            "/erp/category/v1/categories/order",
            axum::routing::put(reorder_categories),
        )
        .route(
            "/erp/category/v1/categories/{id}",
            axum::routing::put(update_category).delete(delete_category),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

/// Categories are shared by the ERP catalogue and the menu, so either app's
/// permission lets a member work with them.
fn may(auth_user: &AuthUser, erp_permission: &str, menu_permission: &str) -> bool {
    auth_user.has_app_permission(APP_ERP, erp_permission)
        || auth_user.has_app_permission(APP_MENU, menu_permission)
        || (menu_permission == "menu:menus:edit"
            && auth_user.has_app_permission(APP_MENU, "menu:categories:edit"))
}

fn coded_error(status: StatusCode, code: &str, message: &str) -> Response {
    json_response(
        status,
        &serde_json::json!({ "code": code, "message": message }),
    )
}

fn write_error(error: CategoryWriteError, failure: &str) -> Response {
    match error {
        CategoryWriteError::NotFound => coded_error(
            StatusCode::NOT_FOUND,
            "category_not_found",
            "Category not found",
        ),
        CategoryWriteError::NameTaken => coded_error(
            StatusCode::CONFLICT,
            "category_name_taken",
            "A category with this name already exists",
        ),
        CategoryWriteError::ListChanged => coded_error(
            StatusCode::CONFLICT,
            "category_list_changed",
            "The categories changed since they were loaded",
        ),
        CategoryWriteError::Storage(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, failure)
        }
    }
}

/// Returns the trimmed name, or the violations of the name and description.
fn checked_input(name: &str, description: String) -> Result<CategoryInput, Vec<String>> {
    let name = name.trim();
    let mut violations = Vec::new();
    if name.is_empty() {
        violations.push("name is required".to_string());
    } else if name.chars().count() > MAX_NAME_CHARS {
        violations.push(format!("name must be at most {MAX_NAME_CHARS} characters"));
    }
    if description.len() > MAX_DESCRIPTION_BYTES {
        violations.push(format!(
            "description must be at most {MAX_DESCRIPTION_BYTES} bytes"
        ));
    }
    if violations.is_empty() {
        Ok(CategoryInput {
            name: name.to_string(),
            description,
        })
    } else {
        Err(violations)
    }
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
struct CategoryOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    id: i64,
    #[serde(serialize_with = "serialize_i64_string")]
    owner_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    updated_at: String,
}

impl From<Category> for CategoryOutput {
    fn from(category: Category) -> Self {
        Self {
            id: category.id,
            owner_id: category.owner_id,
            name: category.name,
            description: category.description,
            created_at: category.created_at,
            updated_at: category.updated_at,
        }
    }
}

#[derive(Serialize)]
struct ListCategoriesOutput {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    categories: Vec<CategoryOutput>,
    #[serde(skip_serializing_if = "is_false")]
    has_more: bool,
    #[serde(skip_serializing_if = "is_zero_i64")]
    limit: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    offset: i64,
    #[serde(skip_serializing_if = "is_zero_i64")]
    total: i64,
}

impl From<ListCategoriesResponse> for ListCategoriesOutput {
    fn from(response: ListCategoriesResponse) -> Self {
        Self {
            categories: response
                .categories
                .into_iter()
                .map(CategoryOutput::from)
                .collect(),
            has_more: response.has_more,
            limit: response.limit,
            offset: response.offset,
            total: response.total,
        }
    }
}

#[derive(Serialize)]
struct CreateCategoryOutput {
    #[serde(serialize_with = "serialize_i64_string")]
    category_id: i64,
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<CreateCategoryResponse> for CreateCategoryOutput {
    fn from(response: CreateCategoryResponse) -> Self {
        Self {
            category_id: response.category_id,
            message: response.message,
        }
    }
}

#[derive(Serialize)]
struct MessageOutput {
    #[serde(skip_serializing_if = "String::is_empty")]
    message: String,
}

impl From<UpdateCategoryResponse> for MessageOutput {
    fn from(response: UpdateCategoryResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<ReorderCategoriesResponse> for MessageOutput {
    fn from(response: ReorderCategoriesResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

impl From<DeleteCategoryResponse> for MessageOutput {
    fn from(response: DeleteCategoryResponse) -> Self {
        Self {
            message: response.message,
        }
    }
}

fn category_payload(category: crate::domain::Category) -> Category {
    Category {
        id: category.id,
        owner_id: category.owner_id,
        name: category.name,
        description: category.description,
        created_at: format_time(category.created_at),
        updated_at: format_time(category.updated_at),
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

async fn resolve_business(
    service: &CategoryService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| permission_denied())
}

async fn list_categories(
    State(service): State<Arc<CategoryService>>,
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
    let req = ListCategoriesRequest { limit, offset };
    let _ = req.validate();
    if !may(&auth_user, "erp:products:view", "menu:menus:view") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service
        .list_categories_page(business_id, req.limit, req.offset)
        .await
    {
        Ok(page) => page,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list categories",
            )
        }
    };
    let categories = page
        .categories
        .into_iter()
        .map(category_payload)
        .collect::<Vec<_>>();
    let has_more = page.offset + (categories.len() as i64) < page.total;
    let response = ListCategoriesResponse {
        has_more,
        categories,
        limit: page.limit,
        offset: page.offset,
        total: page.total,
    };
    json_response(StatusCode::OK, &ListCategoriesOutput::from(response))
}

async fn create_category(
    State(service): State<Arc<CategoryService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateCategoryRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let input = match checked_input(&req.name, req.description) {
        Ok(input) => input,
        Err(violations) => return validation_error_response(violations),
    };
    if !may(&auth_user, "erp:products:create", "menu:menus:edit") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service.create_category(business_id, &input).await {
        Ok(id) => id,
        Err(error) => return write_error(error, "Failed to create category"),
    };
    json_response(
        StatusCode::OK,
        &CreateCategoryOutput::from(CreateCategoryResponse {
            category_id: id,
            message: "Category created successfully".to_string(),
        }),
    )
}

async fn update_category(
    State(service): State<Arc<CategoryService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateCategoryBody>> = match decode_optional_boxed_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateCategoryRequest { id, body };
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    let input = match req.body {
        Some(body) => match checked_input(&body.name, body.description) {
            Ok(input) => Some(input),
            Err(body_violations) => {
                violations.push(format!("body: {}", body_violations.join("; ")));
                None
            }
        },
        None => None,
    };
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if !may(&auth_user, "erp:products:edit", "menu:menus:edit") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let Some(input) = input else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Category body is required");
    };
    if let Err(error) = service.update_category(business_id, req.id, &input).await {
        return write_error(error, "Failed to update category");
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(UpdateCategoryResponse {
            message: "Category updated successfully".to_string(),
        }),
    )
}

async fn delete_category(
    State(service): State<Arc<CategoryService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = DeleteCategoryRequest { id };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if !may(&auth_user, "erp:products:delete", "menu:menus:edit") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.delete_category(business_id, req.id).await {
        return write_error(error, "Failed to delete category");
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(DeleteCategoryResponse {
            message: "Category deleted successfully".to_string(),
        }),
    )
}

/// Returns the ids in the order sent, or the violations: each must be a
/// positive integer, sent once.
fn checked_order(raw: &[String]) -> Result<Vec<i64>, Vec<String>> {
    if raw.len() > MAX_REORDER_IDS {
        return Err(vec![format!(
            "category_ids must hold at most {MAX_REORDER_IDS} ids"
        )]);
    }
    let mut ids = Vec::with_capacity(raw.len());
    let mut seen = std::collections::HashSet::with_capacity(raw.len());
    let mut violations = Vec::new();
    for value in raw {
        match value.trim().parse::<i64>() {
            Ok(id) if id > 0 => {
                if !seen.insert(id) {
                    violations.push(format!("category_ids: {id} is sent twice"));
                }
                ids.push(id);
            }
            _ => violations.push("category_ids must be positive integers".to_string()),
        }
    }
    if violations.is_empty() {
        Ok(ids)
    } else {
        violations.dedup();
        Err(violations)
    }
}

async fn reorder_categories(
    State(service): State<Arc<CategoryService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: ReorderCategoriesBody = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let ids = match checked_order(&body.category_ids) {
        Ok(ids) => ids,
        Err(violations) => return validation_error_response(violations),
    };
    if !may(&auth_user, "erp:products:edit", "menu:menus:edit") {
        return permission_denied();
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(error) = service.reorder_categories(business_id, &ids).await {
        return write_error(error, "Failed to reorder categories");
    }
    json_response(
        StatusCode::OK,
        &MessageOutput::from(ReorderCategoriesResponse {
            message: "Categories reordered successfully".to_string(),
        }),
    )
}

#[cfg(test)]
mod write_tests;
