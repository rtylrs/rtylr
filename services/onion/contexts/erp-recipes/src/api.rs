use crate::{application::Recipes, domain::Error, wire::*};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_ERP,
    http::{contract_body, json_response, onekit_error_response, ContractChecks},
};
use std::sync::Arc;
pub fn router(service: Arc<Recipes>) -> Router {
    Router::new()
        .route("/erp/recipe/v1/recipes/{product_id}", get(read).put(save))
        .with_state(service)
}
async fn caller(s: &Recipes, u: &AuthUser, permission: &str) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_ERP, permission) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn failure(e: Error, msg: &str) -> Response {
    match e {
        Error::Missing => onekit_error_response(StatusCode::NOT_FOUND, "Product not found"),
        Error::Conflict => onekit_error_response(
            StatusCode::CONFLICT,
            "the recipe was changed since it was opened",
        ),
        Error::Invalid(reason) => onekit_error_response(StatusCode::BAD_REQUEST, reason),
        Error::Storage(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg),
    }
}
async fn read(
    State(s): State<Arc<Recipes>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let product = checks.positive_path_id("product_id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "erp:products:view").await?;
    let recipe = s
        .store
        .get(b, product)
        .await
        .map_err(|e| failure(e, "Failed to read recipe"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetRecipeResponse {
            recipe: Some(Box::new(recipe)),
        },
    ))
}
async fn save(
    State(s): State<Arc<Recipes>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let request: SaveRecipeRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    let product = checks.positive_path_id("product_id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, "erp:products:edit").await?;
    let input = *request
        .body
        .ok_or_else(|| onekit_error_response(StatusCode::BAD_REQUEST, "Recipe body is required"))?;
    let recipe = s
        .save(b, u.user_id, product, input)
        .await
        .map_err(|e| failure(e, "Failed to save recipe"))?;
    Ok(json_response(
        StatusCode::OK,
        &SaveRecipeResponse {
            recipe: Some(Box::new(recipe)),
        },
    ))
}
