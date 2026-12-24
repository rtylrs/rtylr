use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, patch, post};
use axum::{Extension, Router};
use onion_hub_user::domain::OnboardError;
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, onekit_error_response, valid_email,
    validation_error_response, ContractChecks,
};
use voxie_contracts::contracts::hub::business::v1::types as dto;

use crate::application::{BusinessError, BusinessService};
use crate::domain::{is_reserved_slug, BusinessProfile};

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BusinessService>) -> Router {
    Router::new()
        .route("/hub/business/v1/businesses/mine", get(list_my_businesses))
        .route("/hub/business/v1/businesses", post(create_sub_business))
        .route(
            "/hub/business/v1/businesses/onboard",
            post(onboard_business),
        )
        .route(
            "/hub/business/v1/businesses/{business_id}",
            get(get_business)
                .put(update_business)
                .delete(delete_business),
        )
        .route("/hub/business/v1/businesses/slug", patch(set_slug))
        .route(
            "/hub/business/v1/businesses/{business_id}/name",
            patch(rename_business),
        )
        .route(
            "/hub/business/v1/businesses/{business_id}/logo",
            patch(set_logo),
        )
        .with_state(service)
}

pub fn public_router(service: Arc<BusinessService>) -> Router {
    Router::new()
        .route(
            "/hub/business/v1/businesses/by-slug",
            get(lookup_business_by_slug),
        )
        .route(
            "/hub/business/v1/businesses/public",
            get(get_public_business),
        )
        .route(
            "/hub/business/v1/businesses/name-exists",
            get(check_business_name_exists),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn parse_path_integer(key: &str, raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid path parameter {key}: must be an integer"),
        )
    })
}

fn require_auth(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.user_id <= 0 {
        Err(permission_denied())
    } else {
        Ok(())
    }
}

fn is_slug_format(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let is_edge = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    if bytes.len() == 1 {
        return is_edge(bytes[0]);
    }
    if bytes.len() > 80 {
        return false;
    }
    is_edge(bytes[0])
        && is_edge(bytes[bytes.len() - 1])
        && bytes.iter().all(|byte| is_edge(*byte) || *byte == b'-')
}

fn map_business(profile: BusinessProfile) -> dto::Business {
    dto::Business {
        id: profile.id,
        name: profile.name,
        logo_url: profile.logo_url,
        address: profile.address,
        phone: profile.contact_phone,
        email: profile.contact_email,
        timezone: profile.timezone,
        currency: profile.currency,
        plan: profile.plan,
        ..Default::default()
    }
}

async fn lookup_business_by_slug(
    State(service): State<Arc<BusinessService>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let slug = first_query_value(raw_query.as_deref(), "slug").unwrap_or_default();
    let mut violations = Vec::new();
    if slug.is_empty() {
        violations.push("slug is required".to_string());
    } else if !is_slug_format(&slug) {
        violations.push("slug has an invalid format".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let normalized = slug.trim().to_ascii_lowercase();
    match service.lookup_by_slug(&normalized).await {
        Ok(Some(result)) => {
            let locations = result
                .locations
                .into_iter()
                .map(|location| dto::PublicLocation {
                    id: location.id,
                    name: location.name,
                    slug: location.slug,
                    address: location.address,
                    timezone: location.timezone,
                    is_active: location.is_active,
                })
                .collect();
            json_response(
                StatusCode::OK,
                &dto::LookupBusinessBySlugResponse {
                    business: Some(Box::new(dto::PublicBusinessSummary {
                        id: result.business.id,
                        name: result.business.name,
                        slug: result.business.slug,
                        logo_url: result.business.logo_url,
                        currency: result.business.currency,
                        r#type: String::new(),
                        timezone: result.business.timezone,
                    })),
                    locations,
                },
            )
        }
        Ok(None) => onekit_error_response(StatusCode::NOT_FOUND, "Business not found"),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to lookup business",
        ),
    }
}

async fn get_public_business(
    State(service): State<Arc<BusinessService>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut business_id = 0i64;
    if let Some(value) = first_query_value(raw_query.as_deref(), "business_id") {
        match value.parse::<i64>() {
            Ok(parsed) => business_id = parsed,
            Err(_) => {
                return onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "invalid query parameter business_id: must be an integer",
                )
            }
        }
    }
    if business_id <= 0 {
        return validation_error_response(vec!["business_id must be greater than 0".to_string()]);
    }
    match service.get_public_business(business_id).await {
        Ok(Some(business)) => json_response(
            StatusCode::OK,
            &dto::GetPublicBusinessResponse {
                business: Some(Box::new(dto::PublicBusinessProfile {
                    id: business.id,
                    name: business.name,
                    logo_url: business.logo_url,
                    currency: business.currency,
                    timezone: business.timezone,
                })),
            },
        ),
        Ok(None) => onekit_error_response(StatusCode::NOT_FOUND, "Business not found"),
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load business")
        }
    }
}

async fn check_business_name_exists(
    State(service): State<Arc<BusinessService>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let name = first_query_value(raw_query.as_deref(), "name").unwrap_or_default();
    if name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    let trimmed = name.trim();
    if is_reserved_slug(trimmed) {
        return json_response(
            StatusCode::OK,
            &dto::CheckBusinessNameExistsResponse { exists: true },
        );
    }
    match service.business_name_exists(trimmed).await {
        Ok(exists) => json_response(
            StatusCode::OK,
            &dto::CheckBusinessNameExistsResponse { exists },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to check business name",
        ),
    }
}

async fn get_business(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_business_id): Path<String>,
) -> Response {
    let mut checks = ContractChecks::default();
    let business_id = match checks.positive_path_id("business_id", &raw_business_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = checks.finish() {
        return response;
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let requested = if business_id <= 0 {
        auth_user.business_id
    } else {
        business_id
    };
    let resolved = match service
        .resolve_business_id(requested, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    match service.get_profile(resolved).await {
        Ok(Some(profile)) => json_response(
            StatusCode::OK,
            &dto::GetBusinessResponse {
                business: Some(Box::new(map_business(profile))),
            },
        ),
        Ok(None) => onekit_error_response(StatusCode::NOT_FOUND, "Business not found"),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get business profile",
        ),
    }
}

async fn set_slug(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::SetSlugRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.slug.is_empty() {
        violations.push("slug is required".to_string());
    } else if !is_slug_format(&req.slug) {
        violations.push("slug has an invalid format".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let business_id = auth_user.business_id;
    if business_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "No business attached to this user");
    }
    let slug = req.slug.trim().to_ascii_lowercase();
    if is_reserved_slug(&slug) {
        return onekit_error_response(StatusCode::CONFLICT, "This slug is reserved.");
    }
    match service
        .update_slug(business_id, auth_user.user_id, &slug)
        .await
    {
        Ok(()) => json_response(StatusCode::OK, &dto::SetSlugResponse { slug }),
        Err(BusinessError::SlugReserved) => {
            onekit_error_response(StatusCode::CONFLICT, "This slug is reserved.")
        }
        Err(BusinessError::NotOwned) => permission_denied(),
        Err(BusinessError::Duplicate) => {
            onekit_error_response(StatusCode::CONFLICT, "That slug is taken.")
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update slug"),
    }
}

async fn update_business(
    State(_service): State<Arc<BusinessService>>,
    Extension(_auth_user): Extension<AuthUser>,
    Path(raw_business_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: dto::UpdateBusinessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match parse_path_integer("business_id", &raw_business_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.business_id = business_id;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.r#type.is_empty() {
        violations.push("type is required".to_string());
    }
    if req.email.is_empty() {
        violations.push("email is required".to_string());
    }
    if !req.email.is_empty() && !valid_email(&req.email) {
        violations.push("email must be a valid email".to_string());
    }
    if req.timezone.is_empty() {
        violations.push("timezone is required".to_string());
    }
    if req.currency.is_empty() {
        violations.push("currency is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    onekit_error_response(
        StatusCode::NOT_IMPLEMENTED,
        "Update business is not implemented",
    )
}

async fn rename_business(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_business_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: dto::RenameBusinessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match parse_path_integer("business_id", &raw_business_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.business_id = business_id;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let name = req.name.trim();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    if name.len() > 255 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Name must be 255 characters or fewer",
        );
    }
    match service
        .rename_business(req.business_id, auth_user.user_id, name)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &dto::RenameBusinessResponse {
                business: Some(Box::new(dto::Business {
                    id: req.business_id,
                    name: name.to_string(),
                    ..Default::default()
                })),
            },
        ),
        Err(BusinessError::NameRequired) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Name is required")
        }
        Err(BusinessError::NotOwned) => permission_denied(),
        Err(BusinessError::Duplicate) => {
            onekit_error_response(StatusCode::CONFLICT, "That business name is already taken")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to rename business",
        ),
    }
}

async fn set_logo(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_business_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: dto::SetLogoRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match parse_path_integer("business_id", &raw_business_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.business_id = business_id;
    let mut violations = Vec::new();
    if req.business_id <= 0 {
        violations.push("business_id must be greater than 0".to_string());
    }
    if req.logo_url.is_empty() {
        violations.push("logo_url is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let logo_url = req.logo_url.trim();
    if logo_url.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Logo URL is required");
    }
    if logo_url.len() > 512 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Logo URL must be 512 characters or fewer",
        );
    }
    match service
        .set_logo(req.business_id, auth_user.user_id, logo_url)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &dto::SetLogoResponse {
                business: Some(Box::new(dto::Business {
                    id: req.business_id,
                    logo_url: logo_url.to_string(),
                    ..Default::default()
                })),
            },
        ),
        Err(BusinessError::LogoRequired) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Logo URL is required")
        }
        Err(BusinessError::NotOwned) => permission_denied(),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to set business logo",
        ),
    }
}

async fn delete_business(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_business_id): Path<String>,
) -> Response {
    let mut checks = ContractChecks::default();
    let business_id = match checks.positive_path_id("business_id", &raw_business_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = checks.finish() {
        return response;
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    match service
        .delete_business(business_id, auth_user.user_id)
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &dto::DeleteBusinessResponse {
                message: "Business deleted".to_string(),
            },
        ),
        Err(BusinessError::CannotDeleteOnly) => onekit_error_response(
            StatusCode::CONFLICT,
            "You cannot delete your only remaining business",
        ),
        Err(BusinessError::NotOwned) => permission_denied(),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete business",
        ),
    }
}

async fn list_my_businesses(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    match service.list_user_businesses(auth_user.user_id).await {
        Ok(businesses) => json_response(
            StatusCode::OK,
            &dto::ListMyBusinessesResponse {
                businesses: businesses
                    .into_iter()
                    .map(|business| dto::BusinessEntry {
                        id: business.id,
                        name: business.name,
                        logo_url: business.logo_url,
                        parent_id: business.parent_id,
                        is_active: business.is_active,
                        is_owned: business.is_owned,
                    })
                    .collect(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list businesses",
        ),
    }
}

async fn create_sub_business(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::CreateSubBusinessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    match req.parent_business_id {
        None => violations.push("parent_business_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("parent_business_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let name = req.name.trim();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let parent_id = req.parent_business_id.unwrap_or(0);
    if parent_id <= 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Parent business id is required");
    }
    match service
        .create_sub_business(name, auth_user.user_id, parent_id)
        .await
    {
        Ok(id) => json_response(StatusCode::OK, &dto::CreateSubBusinessResponse { id }),
        Err(BusinessError::ParentNotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Parent business not found")
        }
        Err(BusinessError::NameRequired) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Name is required")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create sub-business",
        ),
    }
}

async fn onboard_business(
    State(service): State<Arc<BusinessService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::OnboardBusinessRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    if let Err(response) = require_auth(&auth_user) {
        return response;
    }
    let name = req.name.trim();
    match service
        .onboard_business(auth_user.user_id, auth_user.session_id, name)
        .await
    {
        Ok(token) => json_response(StatusCode::OK, &dto::OnboardBusinessResponse { token }),
        Err(OnboardError::NameRequired) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Business name is required")
        }
        Err(OnboardError::NameTaken) => {
            onekit_error_response(StatusCode::CONFLICT, "That business name is already taken")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create business",
        ),
    }
}
