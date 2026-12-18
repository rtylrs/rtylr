use crate::{application::Catalog, domain, wire::*};
use axum::{
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_ERP,
    http::{
        first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
        ContractChecks,
    },
};
use std::sync::Arc;
mod writes;
pub fn router(s: Arc<Catalog>) -> Router {
    Router::new()
        .route("/erp/product/v1/products", get(list).post(writes::create))
        .route(
            "/erp/product/v1/products/{id}",
            get(read::<false>)
                .put(writes::update)
                .delete(writes::delete),
        )
        .route("/erp/product/v1/products/{id}/full", get(read::<true>))
        .route("/erp/product/v1/barcodes/{code}/product", get(barcode))
        .route("/erp/product/v1/products/{id}/attributes", get(attributes))
        .route("/erp/product/v1/dashboard", get(dashboard))
        .route("/erp/product/v1/reorder-suggestions", get(reorder))
        .route("/erp/product/v1/expiry", get(expiry))
        .with_state(s)
}
const VIEW: &str = "erp:products:view";
async fn caller(s: &Catalog, u: &AuthUser, p: &str) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_ERP, p) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn id(raw: &str) -> Result<i64, Response> {
    let mut c = ContractChecks::default();
    let id = c.positive_path_id("id", raw)?;
    c.finish()?;
    Ok(id)
}
fn failed(msg: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg)
}
fn product_error(e: sqlx::Error) -> Response {
    match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "product not found")
        }
        _ => failed("Failed to update product"),
    }
}
async fn list(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let req = ListProductsRequest {
        search: first_query_value(q, "search").unwrap_or_default(),
        category_id: parse_query_i64(q, "category_id")?,
        limit: parse_query_i64(q, "limit")?,
        offset: parse_query_i64(q, "offset")?,
    };
    let b = caller(&s, &u, VIEW).await?;
    let page = s
        .list(b, req)
        .await
        .map_err(|_| failed("Failed to list products"))?;
    Ok(json_response(StatusCode::OK, &page))
}
async fn read<const FULL: bool>(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = id(&raw)?;
    let b = caller(&s, &u, VIEW).await?;
    let p = s
        .store
        .get(b, Some(id), None)
        .await
        .map_err(product_error)?;
    Ok(if FULL {
        json_response(
            StatusCode::OK,
            &GetProductFullResponse {
                product: Some(Box::new(domain::full(p))),
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &GetProductResponse {
                product: Some(Box::new(p)),
            },
        )
    })
}
async fn barcode(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    Path(code): Path<String>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, VIEW).await?;
    let p = s
        .store
        .get(b, None, Some(&code))
        .await
        .map_err(product_error)?;
    Ok(json_response(
        StatusCode::OK,
        &GetProductByBarcodeResponse {
            product: Some(Box::new(p)),
        },
    ))
}
async fn attributes(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = id(&raw)?;
    let b = caller(&s, &u, VIEW).await?;
    let attributes = s
        .store
        .attributes(b, id)
        .await
        .map_err(|_| failed("Failed to load attributes"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListProductAttributesResponse { attributes },
    ))
}
async fn dashboard(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, VIEW).await?;
    let stats = s
        .store
        .dashboard(b)
        .await
        .map_err(|_| failed("Failed to load dashboard"))?;
    Ok(json_response(StatusCode::OK, &stats))
}
async fn reorder(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, VIEW).await?;
    let result = s
        .store
        .reorder(b)
        .await
        .map_err(|_| failed("Failed to load reorder suggestions"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn expiry(
    State(s): State<Arc<Catalog>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    parse_query_i32(q.as_deref(), "days_ahead")?;
    caller(&s, &u, VIEW).await?;
    // Go returns an empty report until batch-level expiry is tracked.
    Ok(json_response(
        StatusCode::OK,
        &ListExpiringItemsResponse::default(),
    ))
}
