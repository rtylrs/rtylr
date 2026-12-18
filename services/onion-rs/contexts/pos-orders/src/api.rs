use crate::{
    application::{can_edit_items, can_manage_orders, OrderObserver, Orders},
    domain::OrderError,
};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::put,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{contract_body, json_response, ContractChecks},
    tenant::TenantResolver,
};
use std::sync::Arc;
use voxie_contracts::contracts::pos::orders::{
    items::v1::types::{UpdateOrderItemStatusRequest, UpdateOrderItemStatusResponse},
    v1::types::{UpdateOrderStatusRequest, UpdateOrderStatusResponse},
};

#[derive(Clone)]
struct Api {
    orders: Orders,
    tenant: Arc<dyn TenantResolver>,
    observer: Arc<dyn OrderObserver>,
}
pub fn router(
    orders: Orders,
    tenant: Arc<dyn TenantResolver>,
    observer: Arc<dyn OrderObserver>,
) -> Router {
    Router::new()
        .route("/pos/orders/v1/orders/{order_id}/status", put(update))
        .route(
            "/pos/orders/items/v1/orders/{order_id}/items/{item_id}/status",
            put(update_item),
        )
        .with_state(Api {
            orders,
            tenant,
            observer,
        })
}
impl Api {
    async fn business(&self, user: &AuthUser, allowed: bool) -> Result<i64, Response> {
        let denied = || ApiError::permission_denied().into_response();
        if !allowed {
            return Err(denied());
        }
        self.tenant
            .resolve_business_id(user.business_id, user.user_id)
            .await
            .map_err(|_| denied())
    }
}

async fn update(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let input = UpdateOrderStatusRequest {
        body: contract_body(request).await?,
        order_id: checks.positive_path_id("order_id", &id)?,
    };
    if let Some(body) = &input.body {
        checks.required("body: status", &body.status)
    }
    checks.finish()?;
    let business = api.business(&user, can_manage_orders(&user)).await?;
    let body = input
        .body
        .ok_or_else(|| ApiError::bad_request("Status is required").into_response())?;
    api.orders
        .set_status(business, input.order_id, &body.status)
        .await
        .map_err(|e| {
            match e {
                OrderError::Missing => ApiError::not_found("Order not found"),
                OrderError::InvalidStatus => ApiError::bad_request("Invalid order status"),
                OrderError::RequiresWorkflow => ApiError::new(
                    StatusCode::CONFLICT,
                    "Order status must be changed through its dedicated flow",
                ),
                OrderError::Internal => ApiError::internal("Failed to update order status"),
            }
            .into_response()
        })?;
    api.observer.changed(business, input.order_id).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateOrderStatusResponse {
            message: "Order status updated".into(),
        },
    ))
}

async fn update_item(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path((id, item)): Path<(String, String)>,
    request: Request,
) -> Result<Response, Response> {
    let mut checks = ContractChecks::default();
    let input = UpdateOrderItemStatusRequest {
        body: contract_body(request).await?,
        order_id: checks.positive_path_id("order_id", &id)?,
        item_id: checks.positive_path_id("item_id", &item)?,
    };
    if let Some(body) = &input.body {
        checks.required("body: status", &body.status)
    }
    checks.finish()?;
    let business = api.business(&user, can_edit_items(&user)).await?;
    let body = input
        .body
        .ok_or_else(|| ApiError::bad_request("Status is required").into_response())?;
    api.orders
        .set_item(business, input.order_id, input.item_id, &body.status)
        .await
        .map_err(|e| {
            match e {
                OrderError::Missing => ApiError::not_found("Order item not found"),
                OrderError::InvalidStatus => ApiError::bad_request("Invalid item status"),
                _ => ApiError::internal("Failed to update item status"),
            }
            .into_response()
        })?;
    api.observer.changed(business, input.order_id).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateOrderItemStatusResponse {
            message: "Item status updated".into(),
        },
    ))
}
