use crate::{application::Inventory, domain, wire::*};
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, post},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_ERP,
    http::{
        contract_body, first_query_value, json_response, onekit_error_response, parse_query_i64,
        validation_error_response,
    },
};
use std::sync::Arc;
pub fn router(s: Arc<Inventory>) -> Router {
    Router::new()
        .route("/erp/inventory/v1/levels", get(levels))
        .route("/erp/inventory/v1/report", get(report::<false>))
        .route("/erp/inventory/v1/low-stock", get(report::<true>))
        .route("/erp/inventory/v1/valuation", get(valuation))
        .route("/erp/inventory/v1/adjust", post(adjust))
        .with_state(s)
}
async fn caller(s: &Inventory, u: &AuthUser, permission: &str) -> Result<i64, Response> {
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
fn bounds(q: Option<&str>) -> Result<(i64, i64), Response> {
    let limit = parse_query_i64(q, "limit")?;
    let offset = parse_query_i64(q, "offset")?.clamp(0, i32::MAX.into());
    Ok((if limit < 1 { 100 } else { limit.min(500) }, offset))
}
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn failed(msg: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg)
}
async fn levels(
    State(s): State<Arc<Inventory>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "erp:inventory:view").await?;
    let ids = domain::products(&first_query_value(q.as_deref(), "product_ids").unwrap_or_default())
        .map_err(bad)?;
    let items = s
        .store
        .levels(b, &ids)
        .await
        .map_err(|_| failed("Failed to load stock levels"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListStockLevelsResponse { items },
    ))
}
async fn report<const LOW: bool>(
    State(s): State<Arc<Inventory>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (limit, offset) = bounds(q.as_deref())?;
    let b = caller(&s, &u, "erp:inventory:view").await?;
    let (items, total, total_value) =
        s.store.report(b, LOW, limit, offset).await.map_err(|_| {
            failed(if LOW {
                "Failed to get low stock products"
            } else {
                "Failed to get inventory report"
            })
        })?;
    let has_more = offset + (items.len() as i64) < total;
    Ok(if LOW {
        json_response(
            StatusCode::OK,
            &GetLowStockResponse {
                items,
                total,
                count: total,
                has_more,
                limit,
                offset,
            },
        )
    } else {
        json_response(
            StatusCode::OK,
            &GetInventoryReportResponse {
                items,
                total,
                total_value,
                has_more,
                limit,
                offset,
            },
        )
    })
}
async fn valuation(
    State(s): State<Arc<Inventory>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let (limit, offset) = bounds(q.as_deref())?;
    let b = caller(&s, &u, "erp:inventory:view").await?;
    let (items, total, total_value) = s
        .store
        .valuation(b, limit, offset)
        .await
        .map_err(|_| failed("Failed to get inventory valuation"))?;
    let has_more = offset + (items.len() as i64) < total;
    Ok(json_response(
        StatusCode::OK,
        &GetValuationResponse {
            items,
            total,
            total_value,
            has_more,
            limit,
            offset,
        },
    ))
}
async fn adjust(
    State(s): State<Arc<Inventory>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    use onion_erp_stock_transfers::infrastructure::adjustment::Error;
    let input: AdjustInventoryRequest = contract_body(req).await?;
    let mut violations = Vec::new();
    match input.product_id {
        None => violations.push("product_id is required".into()),
        Some(id) if id <= 0 => violations.push("product_id must be greater than 0".into()),
        _ => {}
    }
    if input.change.is_none() {
        violations.push("change is required".into())
    }
    if input.r#type.is_empty() {
        violations.push("type is required".into())
    }
    if !violations.is_empty() {
        return Err(validation_error_response(violations));
    }
    let b = caller(&s, &u, "erp:inventory:adjust").await?;
    let change = domain::signed_change(
        &input.r#type,
        input.change.unwrap_or_default(),
        input.warehouse_id.unwrap_or_default(),
    )
    .map_err(bad)?;
    s.adjust(b, input, change).await.map_err(|e| match e {
        Error::Product => onekit_error_response(StatusCode::NOT_FOUND, "Product not found"),
        Error::Warehouse => onekit_error_response(StatusCode::NOT_FOUND, "Warehouse not found"),
        Error::Required => bad("Choose the warehouse this change applies to"),
        Error::Insufficient => onekit_error_response(
            StatusCode::CONFLICT,
            "Not enough stock in this warehouse for this change",
        ),
        Error::Storage => failed("Failed to adjust inventory"),
    })?;
    Ok(json_response(
        StatusCode::OK,
        &AdjustInventoryResponse {
            message: "Inventory adjusted successfully".into(),
        },
    ))
}
