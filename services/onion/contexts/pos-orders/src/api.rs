use crate::{
    application::{can_edit_items, can_manage_orders, OrderObserver, Orders},
    domain::OrderError,
};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{contract_body, json_response, ContractChecks},
    tenant::TenantResolver,
};
use std::sync::Arc;
mod adjustments;
mod driver;
mod legacy;
pub fn operator_header(request: &Request) -> String {
    legacy::operator(request)
}
pub async fn register_actor(
    orders: &Orders,
    change: crate::application::resume::Change<'_, ()>,
    location: i64,
    occurred: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<crate::application::resume::Actor, Response> {
    let (actor, user) = change
        .identify_when(orders.repository.as_ref(), location, occurred)
        .await
        .map_err(|reason| legacy::failure(crate::domain::resume::Failure::Actor(reason), ""))?;
    if !onion_platform::auth::has_scoped_app_permission(
        &user,
        onion_platform::authorization::APP_POS,
        "pos:register:use",
        "pos_location",
        &location.to_string(),
    ) {
        return Err(ApiError::permission_denied().into_response());
    }
    Ok(actor)
}
pub async fn register_access(
    orders: &Orders,
    gate: &crate::application::resume::Gate,
    user: &AuthUser,
    business: i64,
    location: i64,
    request: Request,
) -> Result<(), Response> {
    let actor = till_actor(orders, gate, user, business, location, request).await?;
    if !onion_platform::auth::has_scoped_app_permission(
        &actor,
        onion_platform::authorization::APP_POS,
        "pos:register:use",
        "pos_location",
        &location.to_string(),
    ) {
        return Err(ApiError::permission_denied().into_response());
    }
    Ok(())
}
pub async fn till_actor(
    orders: &Orders,
    gate: &crate::application::resume::Gate,
    user: &AuthUser,
    business: i64,
    location: i64,
    request: Request,
) -> Result<AuthUser, Response> {
    let token = legacy::operator(&request);
    if location <= 0 && !token.is_empty() {
        return Err(
            ApiError::bad_request("location_id is required with a PIN sign-in").into_response(),
        );
    }
    let (_, actor) = till_identity(orders, gate, user, business, location, &token).await?;
    Ok(actor)
}
/// Whose PIN token this is, with what they may do now. Without a token it is
/// the account the till is signed in with, which has no roster id.
pub async fn till_identity(
    orders: &Orders,
    gate: &crate::application::resume::Gate,
    user: &AuthUser,
    business: i64,
    location: i64,
    token: &str,
) -> Result<(crate::application::resume::Actor, AuthUser), Response> {
    let change = crate::application::resume::Change {
        business,
        user,
        id: 0,
        edit: (),
        token,
        gate,
    };
    change
        .identify_at(orders.repository.as_ref(), location)
        .await
        .map_err(|reason| legacy::failure(crate::domain::resume::Failure::Actor(reason), ""))
}
mod settlement;
#[cfg(test)]
mod tests;
use voxie_contracts::contracts::pos::orders::{
    items::v1::types::{UpdateOrderItemStatusRequest, UpdateOrderItemStatusResponse},
    v1::types::{UpdateOrderStatusRequest, UpdateOrderStatusResponse},
};

#[derive(Clone)]
struct Api {
    gate: Arc<crate::application::resume::Gate>,
    orders: Orders,
    tenant: Arc<dyn TenantResolver>,
    observer: Arc<dyn OrderObserver>,
}
pub fn public_router(orders: Orders, observer: Arc<dyn OrderObserver>) -> Router {
    Router::new()
        .route(
            "/pos/orders/v1/orders/public",
            axum::routing::post(checkout).layer(Extension(observer)),
        )
        .route(
            "/pos/orders/v1/orders/{order_id}/public-status",
            get(public_status),
        )
        .with_state(orders)
}
async fn checkout(
    State(orders): State<Orders>,
    Extension(observer): Extension<Arc<dyn OrderObserver>>,
    request: Request,
) -> Result<Response, Response> {
    use crate::application::checkout::Failure;
    use voxie_contracts::contracts::pos::orders::v1::types::CreatePublicOrderRequest;
    let req: CreatePublicOrderRequest = contract_body(request).await?;
    let mut errors = Vec::new();
    if req.owner_id <= 0 {
        errors.push("owner_id must be greater than 0".into())
    }
    if req.items.is_empty() {
        errors.push("items must have at least 1 items".into())
    }
    for item in &req.items {
        let mut fields = Vec::new();
        if item.menu_item_id <= 0 {
            fields.push("menu_item_id must be greater than 0")
        }
        if item.quantity <= 0.0 {
            fields.push("quantity must be greater than 0")
        }
        if !fields.is_empty() {
            errors.push(format!("items: {}", fields.join("; ")))
        }
    }
    if !errors.is_empty() {
        return Err(onion_platform::http::validation_error_response(errors));
    }
    let result = orders
        .checkout(&req, observer.as_ref())
        .await
        .map_err(|err| {
            match err {
                Failure::Unavailable => ApiError::new(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "One or more items are no longer available",
                ),
                Failure::Stock(name) => ApiError::new(
                    StatusCode::CONFLICT,
                    format!("item is out of stock: {name}"),
                ),
                Failure::Internal => ApiError::internal("Failed to create order"),
            }
            .into_response()
        })?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn public_status(
    State(orders): State<Orders>,
    Path(id): Path<String>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Response, Response> {
    use onion_platform::http::{first_query_value, parse_query_i64};
    use voxie_contracts::contracts::pos::orders::v1::types::{
        GetPublicOrderStatusRequest, GetPublicOrderStatusResponse,
    };
    let query = raw.as_deref();
    let mut checks = ContractChecks::default();
    let req = GetPublicOrderStatusRequest {
        order_id: checks.positive_path_id("order_id", &id)?,
        business_id: first_query_value(query, "business_id")
            .map(|_| parse_query_i64(query, "business_id"))
            .transpose()?,
        public_token: first_query_value(query, "public_token").unwrap_or_default(),
    };
    checks.required_positive("business_id", req.business_id);
    checks.required("public_token", &req.public_token);
    checks.finish()?;
    let (order_number, status) = orders
        .public_status(
            req.business_id.unwrap_or_default(),
            req.order_id,
            &req.public_token,
        )
        .await
        .map_err(|e| {
            match e {
                OrderError::Missing => ApiError::not_found("Order not found"),
                _ => ApiError::internal("Failed to fetch order status"),
            }
            .into_response()
        })?;
    Ok(json_response(
        StatusCode::OK,
        &GetPublicOrderStatusResponse {
            order_id: req.order_id,
            order_number,
            status,
        },
    ))
}
pub fn router(
    orders: Orders,
    tenant: Arc<dyn TenantResolver>,
    observer: Arc<dyn OrderObserver>,
    gate: Arc<crate::application::resume::Gate>,
) -> Router {
    Router::new()
        .route("/pos/orders/{id}/resume", put(legacy::resume))
        .merge(settlement::routes())
        .route(
            "/pos/orders/discounts/v1/orders/{order_id}/discount",
            axum::routing::post(adjustments::discount),
        )
        .route(
            "/pos/orders/splits/v1/orders/{order_id}/split",
            axum::routing::post(adjustments::split),
        )
        .route("/pos/orders/holds/v1/orders/held", get(held))
        .route(
            "/pos/orders/holds/v1/orders/{order_id}/hold",
            axum::routing::post(hold),
        )
        .route("/pos/orders/v1/orders", get(list).post(create))
        .route("/pos/orders/compat", axum::routing::post(legacy::create))
        .route("/pos/orders", get(legacy::list))
        .route("/pos/orders/v1/orders/{order_id}", get(detail))
        .route("/pos/orders/v1/orders/{order_id}/status", put(update))
        .route("/pos/orders/v1/orders/{order_id}/driver", put(driver::set))
        .route(
            "/pos/orders/items/v1/orders/{order_id}/items/{item_id}/status",
            put(update_item),
        )
        .with_state(Api {
            gate,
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

async fn create(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    use crate::domain::resume::{valid_type, Edit, Line, RegisterSale};
    use voxie_contracts::contracts::pos::orders::v1::types::{
        CreateOrderRequest, CreateOrderResponse,
    };
    let req: CreateOrderRequest = contract_body(request).await?;
    if req.items.is_empty() {
        return Err(onion_platform::http::validation_error_response(vec![
            "items must have at least 1 items".into(),
        ]));
    }
    let bad = |msg: &str| ApiError::bad_request(msg).into_response();
    if req.session_id < 0 {
        return Err(bad("Invalid session ID"));
    }
    if !req.r#type.is_empty() && !valid_type(&req.r#type) {
        return Err(bad("Unsupported order type"));
    }
    let mut items = Vec::with_capacity(req.items.len());
    for line in req.items {
        if line.quantity <= 0.0 {
            return Err(bad("Item quantity must be positive"));
        }
        if line.menu_item_id <= 0 {
            return Err(bad("Each item must reference a menu item"));
        }
        items.push(Line {
            menu_item_id: line.menu_item_id,
            quantity: line.quantity,
            discount_pct: line.discount_pct,
            notes: line.notes,
            ..Default::default()
        });
    }
    let sale = RegisterSale {
        session_id: req.session_id,
        payment_method: req.payment_method,
        edit: Edit {
            table_id: req.table_id,
            location_id: req.location_id,
            r#type: req.r#type,
            customer_id: req.customer_id,
            customer_name: req.customer_name,
            notes: req.notes,
            kitchen_notes: req.kitchen_notes,
            items,
            ..Default::default()
        },
    };
    let business = api.business(&user, can_edit_items(&user)).await?;
    let (order_id, order_number) = api
        .orders
        .register_sale(business, user.user_id, &sale, false)
        .await
        .map_err(|e| legacy::failure(e, "Failed to create order"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateOrderResponse {
            order_id,
            order_number,
            message: "Order created".into(),
        },
    ))
}

async fn held(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pos::orders::holds::v1::types::ListHeldOrdersResponse;
    let business = api
        .business(&user, crate::application::can_view_pos(&user))
        .await?;
    let orders = api
        .orders
        .repository
        .held(business)
        .await
        .map_err(|_| ApiError::internal("Failed to list held orders").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &ListHeldOrdersResponse { orders },
    ))
}
async fn hold(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pos::orders::holds::v1::types::{
        HoldOrderRequest, HoldOrderResponse,
    };
    let mut req: HoldOrderRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    req.order_id = checks.positive_path_id("order_id", &id)?;
    checks.required("reason", &req.reason);
    checks.finish()?;
    let business = api.business(&user, can_edit_items(&user)).await?;
    api.orders
        .hold(business, req.order_id, &req.reason)
        .await
        .map_err(|e| {
            match e {
                OrderError::Missing => ApiError::not_found("Order not found"),
                _ => ApiError::internal("Failed to hold order"),
            }
            .into_response()
        })?;
    api.observer.changed(business, req.order_id).await;
    Ok(json_response(
        StatusCode::OK,
        &HoldOrderResponse {
            message: "Order held successfully".into(),
        },
    ))
}

async fn detail(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
) -> Result<Response, Response> {
    use voxie_contracts::contracts::pos::orders::v1::types::{
        GetOrderDetailRequest, GetOrderDetailResponse,
    };
    let mut checks = ContractChecks::default();
    let req = GetOrderDetailRequest {
        order_id: checks.positive_path_id("order_id", &id)?,
    };
    checks.finish()?;
    let business = api
        .business(&user, crate::application::can_view(&user))
        .await?;
    let order = api
        .orders
        .repository
        .detail(business, req.order_id)
        .await
        .map_err(|e| {
            match e {
                OrderError::Missing => ApiError::not_found("Order not found"),
                _ => ApiError::internal("Failed to get order"),
            }
            .into_response()
        })?;
    Ok(json_response(
        StatusCode::OK,
        &GetOrderDetailResponse {
            order: Some(Box::new(order)),
        },
    ))
}

async fn list(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Response, Response> {
    use onion_platform::http::{first_query_value, parse_query_i64, validation_error_response};
    let query = raw.as_deref();
    let value = |key| first_query_value(query, key).unwrap_or_default();
    let req = crate::domain::ListOrdersRequest {
        session_id: first_query_value(query, "session_id")
            .map(|_| parse_query_i64(query, "session_id"))
            .transpose()?,
        status: value("status"),
        date_from: value("date_from"),
        date_to: value("date_to"),
        search: value("search"),
        page: parse_query_i64(query, "page")?,
        page_size: parse_query_i64(query, "page_size")?,
    };
    if req.session_id.is_some_and(|v| v < 0) {
        return Err(validation_error_response(vec![
            "session_id must be greater than or equal to 0".into(),
        ]));
    }
    let response = load_page(&api, &user, &req).await?;
    Ok(json_response(StatusCode::OK, &response))
}

async fn load_page(
    api: &Api,
    user: &AuthUser,
    req: &crate::domain::ListOrdersRequest,
) -> Result<crate::domain::ListOrdersResponse, Response> {
    for (key, date) in [("date_from", &req.date_from), ("date_to", &req.date_to)] {
        if !date.is_empty()
            && (date.len() != 10 || chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err())
        {
            return Err(
                ApiError::bad_request(format!("{key} must be in YYYY-MM-DD format"))
                    .into_response(),
            );
        }
    }
    let business = api
        .business(user, crate::application::can_view(user))
        .await?;
    api.orders
        .repository
        .list(business, req)
        .await
        .map_err(|_| ApiError::internal("Failed to list orders").into_response())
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
