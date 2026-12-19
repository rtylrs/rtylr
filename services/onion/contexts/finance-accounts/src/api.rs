use crate::{application::Accounts, wire::*};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{
        contract_body, contract_optional_body, json_response, onekit_error_response,
        parse_query_i64, ContractChecks,
    },
};
use std::sync::Arc;
mod bank;
mod feeds;
mod journal;
pub fn router(s: Arc<Accounts>) -> Router {
    Router::new()
        .route("/finance/bank-feeds", get(feeds::list))
        .route("/finance/bank-feeds/sync", axum::routing::post(feeds::sync))
        .route(
            "/finance/reconciliation/v1/reconciliation",
            get(feeds::overview),
        )
        .route(
            "/finance/reconciliation/v1/reconciliation/match",
            axum::routing::post(feeds::reconcile),
        )
        .route(
            "/finance/bank-account/v1/bank-accounts",
            get(bank::list).post(bank::create),
        )
        .route(
            "/finance/bank-account/v1/bank-accounts/{id}",
            get(bank::detail),
        )
        .route(
            "/finance/journal/v1/entries",
            get(journal::list).post(journal::create),
        )
        .route("/finance/journal/v1/entries/{id}", get(journal::detail))
        .route("/finance/account/v1/accounts", get(list).post(create))
        .route(
            "/finance/account/v1/accounts/{id}",
            put(update).delete(delete),
        )
        .route("/finance/account/v1/chart-of-accounts", get(chart))
        .with_state(s)
}
async fn business(s: &Accounts, u: &AuthUser) -> Result<i64, Response> {
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| {
            onekit_error_response(
                StatusCode::FORBIDDEN,
                "You don't have permission to access this resource",
            )
        })
}
fn failure(e: sqlx::Error, op: &str) -> Response {
    if matches!(e, sqlx::Error::RowNotFound) {
        return onekit_error_response(StatusCode::NOT_FOUND, "Account not found");
    }
    onekit_error_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        &format!("Failed to {op}"),
    )
}
async fn list(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let page = parse_query_i64(q.as_deref(), "page")?;
    let size = parse_query_i64(q.as_deref(), "page_size")?;
    let b = business(&s, &u).await?;
    let result = s
        .list(b, page, size)
        .await
        .map_err(|e| failure(e, "list accounts"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn chart(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u).await?;
    let tree = s
        .store
        .chart(b)
        .await
        .map_err(|e| failure(e, "load chart of accounts"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetChartOfAccountsResponse { tree },
    ))
}
async fn create(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateAccountRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.required("type", &f.r#type);
    c.required("currency", &f.currency);
    c.required_nonnegative("balance", f.balance);
    c.finish()?;
    let b = business(&s, &u).await?;
    let body = UpdateAccountBody {
        name: f.name,
        code: f.code,
        r#type: f.r#type,
        currency: f.currency,
        balance: f.balance.unwrap_or_default(),
        is_active: f.is_active,
    };
    let id = s
        .store
        .save(b, None, body)
        .await
        .map_err(|e| failure(e, "create account"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateAccountResponse {
            id,
            message: "Account created successfully".into(),
        },
    ))
}
async fn update(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdateAccountBody>> = contract_optional_body(req).await?.map(Box::new);
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    if let Some(body) = &body {
        let mut fields = ContractChecks::default();
        fields.required("name", &body.name);
        fields.required("type", &body.r#type);
        fields.required_nonnegative("balance", Some(body.balance));
        c.nested("body", fields)
    }
    c.finish()?;
    let b = business(&s, &u).await?;
    let body = body.ok_or_else(|| {
        onekit_error_response(StatusCode::BAD_REQUEST, "Account body is required")
    })?;
    s.store
        .save(b, Some(id), *body)
        .await
        .map_err(|e| failure(e, "update account"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateAccountResponse {
            message: "Account updated successfully".into(),
        },
    ))
}
async fn delete(
    State(s): State<Arc<Accounts>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", &raw)?;
    c.finish()?;
    let b = business(&s, &u).await?;
    s.store
        .delete(b, id)
        .await
        .map_err(|e| failure(e, "delete account"))?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteAccountResponse {
            message: "Account deleted successfully".into(),
        },
    ))
}
