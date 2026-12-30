use crate::{
    application::Expenses,
    domain::{category_name, CategoryError},
    wire::*,
};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_FINANCE,
    http::{
        contract_body, contract_optional_body, json_response, onekit_error_response, ContractChecks,
    },
};
use std::sync::Arc;
#[cfg(test)]
mod approval_tests;
mod records;
mod review;
#[cfg(test)]
mod review_tests;
mod suppliers;
const CREATE: &str = "finance:expenses:create";
const VIEW: &str = "finance:expenses:view";
const MANAGE_BILLS: &str = "finance:bills:manage";
pub fn router(s: Arc<Expenses>) -> Router {
    Router::new()
        .route(
            "/finance/expenses/v1/expenses",
            get(records::list).post(records::create),
        )
        .route(
            "/finance/expenses/v1/expenses/{id}",
            get(review::detail)
                .put(records::update)
                .delete(records::delete),
        )
        .route(
            "/finance/expenses/v1/expenses/{id}/review",
            axum::routing::patch(review::submit),
        )
        .route(
            "/finance/expenses/v1/expenses/{id}/status",
            axum::routing::patch(records::status),
        )
        .route("/finance/expenses/v1/suppliers", get(suppliers::list))
        .route("/finance/expenses/v1/categories", get(list).post(create))
        .route(
            "/finance/expenses/v1/categories/{id}",
            put(update).delete(remove),
        )
        .with_state(s)
}
async fn caller(s: &Expenses, u: &AuthUser, p: &str) -> Result<i64, Response> {
    caller_with_any(s, u, &[p]).await
}
async fn caller_with_any(s: &Expenses, u: &AuthUser, any: &[&str]) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !any.iter().any(|p| u.has_app_permission(APP_FINANCE, p)) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn failed(msg: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg)
}
fn failure(e: CategoryError, msg: &str) -> Response {
    match e {
        CategoryError::Missing => {
            onekit_error_response(StatusCode::NOT_FOUND, "Expense category not found")
        }
        CategoryError::Taken => onekit_error_response(
            StatusCode::CONFLICT,
            "Another category already uses this name",
        ),
        CategoryError::InUse => onekit_error_response(
            StatusCode::CONFLICT,
            "This category still has expenses and cannot be deleted",
        ),
        CategoryError::Storage => failed(msg),
    }
}
async fn list(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, VIEW).await?;
    let categories = s
        .store
        .categories(b)
        .await
        .map_err(|_| failed("Failed to list expense categories"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListExpenseCategoriesResponse { categories },
    ))
}
async fn create(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateExpenseCategoryRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("name", &f.name);
    checks.finish()?;
    let b = caller(&s, &u, CREATE).await?;
    let (category, created) = s
        .create_category(
            b,
            u.user_id,
            category_name(&f.name).map_err(bad)?,
            f.color.trim(),
        )
        .await
        .map_err(|_| failed("Failed to create expense category"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateExpenseCategoryResponse {
            category: Some(Box::new(category)),
            created,
        },
    ))
}
async fn update(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdateExpenseCategoryBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        let mut nested = ContractChecks::default();
        nested.required("name", &body.name);
        checks.nested("body", nested)
    }
    checks.finish()?;
    let b = caller(&s, &u, CREATE).await?;
    let body = body.ok_or_else(|| bad("Category body is required"))?;
    let error = |e| failure(e, "Failed to update expense category");
    s.store
        .rename(
            b,
            id,
            category_name(&body.name).map_err(bad)?,
            body.color.trim(),
        )
        .await
        .map_err(error)?;
    s.invalidate(b).await;
    let category = s.store.category(b, id).await.map_err(error)?;
    Ok(json_response(
        StatusCode::OK,
        &UpdateExpenseCategoryResponse {
            category: Some(Box::new(category)),
        },
    ))
}
async fn remove(
    State(s): State<Arc<Expenses>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    checks.finish()?;
    let b = caller(&s, &u, CREATE).await?;
    s.store
        .remove_category(b, id)
        .await
        .map_err(|e| failure(e, "Failed to delete expense category"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteExpenseCategoryResponse {
            message: "Expense category deleted successfully".into(),
        },
    ))
}
