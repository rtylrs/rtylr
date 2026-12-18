use crate::{application::Customers, customer::*, dashboard::TopCustomer};
use axum::{
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{APP_CRM, APP_FINANCE},
    http::{
        first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
        ContractChecks,
    },
};
use std::sync::Arc;
pub fn router(s: Arc<Customers>) -> Router {
    Router::new()
        .route("/crm/customer/v1/customers", get(list::<false>))
        .route("/crm/customer/v1/customers/{id}", get(detail))
        .route("/crm/dashboard/v1/dashboard", get(dashboard::<false>))
        .route("/crm/customers", get(list::<true>))
        .route("/crm/customers/detail", get(legacy_detail))
        .route("/crm/dashboard", get(dashboard::<true>))
        .with_state(s)
}
async fn caller(
    s: &Customers,
    u: &AuthUser,
    permission: &str,
    list: bool,
) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, permission)
        && !(list
            && u.has_app_access(APP_FINANCE)
            && ["finance:invoices:view", "finance:invoices:create"]
                .iter()
                .any(|p| u.has_app_permission(APP_FINANCE, p)))
    {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
async fn list<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let text = |key: &str| first_query_value(q, key).unwrap_or_default();
    let number = |key: &str| {
        if LEGACY {
            parse_query_i32(q, key).map(i64::from)
        } else {
            parse_query_i64(q, key)
        }
    };
    let f = ListCustomersRequest {
        search: text("search"),
        tier: text("tier"),
        tag: text("tag"),
        page: number("page")?,
        page_size: number("page_size")?,
    };
    if LEGACY {
        number("limit")?;
        number("offset")?;
    }
    let b = caller(&s, &u, "crm:customers:view", true).await?;
    let page = s
        .repo
        .list(b, f)
        .await
        .map_err(|_| failed("Failed to list customers"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Page {
            customers: Vec<Customer>,
            total: i64,
            page: i64,
            page_size: i64,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Page {
                customers: page.customers,
                total: page.total,
                page: page.page,
                page_size: page.page_size,
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &page))
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
async fn detail(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    read(&s, &u, path(&raw)?).await
}
async fn legacy_detail(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    read(&s, &u, i64::from(parse_query_i32(q.as_deref(), "id")?)).await
}
async fn read(s: &Customers, u: &AuthUser, id: i64) -> Result<Response, Response> {
    let b = caller(s, u, "crm:customers:view", false).await?;
    if id == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Customer ID is required",
        ));
    }
    let customer = s
        .repo
        .get(b, id)
        .await
        .map_err(|_| failed("Failed to get customer"))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Customer not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetCustomerResponse {
            customer: Some(Box::new(customer)),
        },
    ))
}
async fn dashboard<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view", false).await?;
    let result = s
        .repo
        .dashboard(b)
        .await
        .map_err(|_| failed("Failed to get dashboard stats"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Dashboard {
            total_customers: i64,
            new_this_month: i64,
            active_loyalty_members: i64,
            top_customers: Vec<TopCustomer>,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Dashboard {
                total_customers: result.total_customers,
                new_this_month: result.new_this_month,
                active_loyalty_members: result.active_loyalty_members,
                top_customers: result.top_customers,
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &result))
}
