use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::booking_outbox::format_rfc3339_nano;
use onion_platform::http::{first_query_value, json_response, onekit_error_response};
use onion_platform::json::GoFloat;
use serde::{Deserialize, Serialize};

use crate::application::StoreOrdersService;
use crate::domain::{
    StoreOrder, StoreOrderDetail, StoreOrderError, StoreOrderInput, StoreOrderItem,
    StoreOrderItemInput, INVALID_AMOUNT_MESSAGE,
};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<StoreOrdersService>) -> Router {
    Router::new()
        .route(
            "/store/orders",
            get(list_orders).post(create_order).put(update_order),
        )
        .route("/store/orders/detail", get(get_order_detail))
        .with_state(service)
}

#[derive(Serialize)]
struct OrderPayload {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(rename = "OwnerID")]
    owner_id: i64,
    #[serde(rename = "BusinessID")]
    business_id: i64,
    #[serde(rename = "CustomerEmail")]
    customer_email: String,
    #[serde(rename = "CustomerName")]
    customer_name: String,
    #[serde(rename = "CustomerPhone")]
    customer_phone: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "Subtotal")]
    subtotal: GoFloat,
    #[serde(rename = "Tax")]
    tax: GoFloat,
    #[serde(rename = "ShippingCost")]
    shipping_cost: GoFloat,
    #[serde(rename = "Total")]
    total: GoFloat,
    #[serde(rename = "ShippingAddress")]
    shipping_address: String,
    #[serde(rename = "Notes")]
    notes: String,
    #[serde(rename = "CreatedAt")]
    created_at: String,
    #[serde(rename = "UpdatedAt")]
    updated_at: String,
}

#[derive(Serialize)]
struct ItemPayload {
    #[serde(rename = "ID")]
    id: i64,
    #[serde(rename = "OrderID")]
    order_id: i64,
    #[serde(rename = "ProductID")]
    product_id: i64,
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Quantity")]
    quantity: i64,
    #[serde(rename = "Price")]
    price: GoFloat,
    #[serde(rename = "Total")]
    total: GoFloat,
    #[serde(rename = "CreatedAt")]
    created_at: String,
}

#[derive(Serialize)]
struct ListResponse {
    orders: Vec<OrderPayload>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[derive(Serialize)]
struct DetailResponse {
    order: OrderPayload,
    items: Vec<ItemPayload>,
}

#[derive(Serialize)]
struct CreateResponse {
    id: i64,
    message: String,
}

#[derive(Serialize)]
struct UpdateResponse {
    message: String,
}

#[derive(Deserialize, Default)]
struct OrderItemInputRequest {
    #[serde(
        default,
        rename = "ProductID",
        alias = "productID",
        alias = "ProductId",
        alias = "productid",
        alias = "product_id",
        alias = "PRODUCTID"
    )]
    product_id: i64,
    #[serde(default, rename = "Name", alias = "name", alias = "NAME")]
    name: String,
    #[serde(default, rename = "Quantity", alias = "quantity", alias = "QUANTITY")]
    quantity: i64,
    #[serde(default, rename = "Price", alias = "price", alias = "PRICE")]
    price: f64,
    #[serde(default, rename = "Total", alias = "total", alias = "TOTAL")]
    total: f64,
}

#[derive(Deserialize, Default)]
struct CreateRequest {
    #[serde(default)]
    customer_email: String,
    #[serde(default)]
    customer_name: String,
    #[serde(default)]
    customer_phone: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    subtotal: f64,
    #[serde(default)]
    tax: f64,
    #[serde(default)]
    shipping_cost: f64,
    #[serde(default)]
    total: f64,
    #[serde(default)]
    shipping_address: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    items: Vec<OrderItemInputRequest>,
    #[serde(default)]
    marketing_opt_in: bool,
}

#[derive(Deserialize, Default)]
struct UpdateRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    customer_email: Option<String>,
    #[serde(default)]
    customer_name: Option<String>,
    #[serde(default)]
    customer_phone: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    shipping_address: Option<String>,
    #[serde(default)]
    notes: Option<String>,
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => format_rfc3339_nano(time.and_utc()),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn order_payload(order: StoreOrder) -> OrderPayload {
    OrderPayload {
        id: order.id,
        owner_id: order.owner_id,
        business_id: order.business_id,
        customer_email: order.customer_email,
        customer_name: order.customer_name,
        customer_phone: order.customer_phone,
        status: order.status,
        subtotal: GoFloat(order.subtotal),
        tax: GoFloat(order.tax),
        shipping_cost: GoFloat(order.shipping_cost),
        total: GoFloat(order.total),
        shipping_address: order.shipping_address,
        notes: order.notes,
        created_at: format_time(order.created_at),
        updated_at: format_time(order.updated_at),
    }
}

fn item_payload(item: StoreOrderItem) -> ItemPayload {
    ItemPayload {
        id: item.id,
        order_id: item.order_id,
        product_id: item.product_id,
        name: item.name,
        quantity: item.quantity,
        price: GoFloat(item.price),
        total: GoFloat(item.total),
        created_at: format_time(item.created_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "Request body too large"))
}

fn decode_legacy_body<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let Some(start) = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    else {
        return Ok(T::default());
    };
    let end = bytes
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        .unwrap_or(start);
    if &bytes[start..=end] == b"null" {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "Invalid request"))
}

async fn resolve_business(
    service: &StoreOrdersService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn integer_parse_reason(error: &std::num::ParseIntError) -> &'static str {
    use std::num::IntErrorKind;
    match error.kind() {
        IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => "value out of range",
        _ => "invalid syntax",
    }
}

fn query_i32(raw_query: Option<&str>, key: &str) -> Result<i32, Response> {
    let Some(value) = first_query_value(raw_query, key) else {
        return Ok(0);
    };
    value.parse::<i32>().map_err(|error| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!(
                "invalid query parameter {key:?}: strconv.ParseInt: parsing {value:?}: {}",
                integer_parse_reason(&error)
            ),
        )
    })
}

fn query_i64(raw_query: Option<&str>, key: &str) -> Result<i64, Response> {
    let Some(value) = first_query_value(raw_query, key) else {
        return Ok(0);
    };
    value.parse::<i64>().map_err(|error| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!(
                "invalid query parameter {key:?}: strconv.ParseInt: parsing {value:?}: {}",
                integer_parse_reason(&error)
            ),
        )
    })
}

async fn list_orders(
    State(service): State<Arc<StoreOrdersService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let query = raw_query.as_deref();
    let limit = match query_i32(query, "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let offset = match query_i32(query, "offset") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let page = match service.list_paginated(business_id, limit, offset).await {
        Ok(page) => page,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list orders",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResponse {
            orders: page.orders.into_iter().map(order_payload).collect(),
            total: page.total,
            limit: page.limit,
            offset: page.offset,
        },
    )
}

async fn get_order_detail(
    State(service): State<Arc<StoreOrdersService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let id = match query_i64(raw_query.as_deref(), "id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let detail = match service.get_detail(business_id, id).await {
        Ok(detail) => detail,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get order detail",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &DetailResponse {
            order: order_payload(detail.order),
            items: detail.items.into_iter().map(item_payload).collect(),
        },
    )
}

async fn create_order(
    State(service): State<Arc<StoreOrdersService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.customer_email.is_empty() && req.customer_name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Customer info is required");
    }
    let status_trimmed = req.status.trim();
    if !status_trimmed.is_empty() && !status_trimmed.eq_ignore_ascii_case("pending") {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "New orders must start with status pending",
        );
    }
    if req.subtotal < 0.0 || req.tax < 0.0 || req.shipping_cost < 0.0 || req.total < 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Monetary amounts cannot be negative",
        );
    }
    for item in &req.items {
        if item.quantity <= 0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Item quantity must be positive",
            );
        }
        if item.price < 0.0 || item.total < 0.0 {
            return onekit_error_response(
                StatusCode::BAD_REQUEST,
                "Item amounts cannot be negative",
            );
        }
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let input = StoreOrderInput {
        customer_email: req.customer_email,
        customer_name: req.customer_name,
        customer_phone: req.customer_phone,
        status: req.status,
        subtotal: req.subtotal,
        tax: req.tax,
        shipping_cost: req.shipping_cost,
        total: req.total,
        shipping_address: req.shipping_address,
        notes: req.notes,
        items: req
            .items
            .into_iter()
            .map(|item| StoreOrderItemInput {
                product_id: item.product_id,
                name: item.name,
                quantity: item.quantity,
                price: item.price,
                total: item.total,
            })
            .collect(),
        marketing_opt_in: req.marketing_opt_in,
    };
    let id = match service.create(auth_user.user_id, business_id, input).await {
        Ok(id) => id,
        Err(StoreOrderError::InvalidAmount) => {
            return onekit_error_response(StatusCode::BAD_REQUEST, INVALID_AMOUNT_MESSAGE)
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create order",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResponse {
            id,
            message: "Order created successfully".to_string(),
        },
    )
}

async fn update_order(
    State(service): State<Arc<StoreOrdersService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateRequest = match decode_legacy_body(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    if !auth_user.is_business_admin() {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let detail: StoreOrderDetail = match service.get_detail(business_id, req.id).await {
        Ok(detail) => detail,
        Err(StoreOrderError::Missing) => {
            return onekit_error_response(StatusCode::NOT_FOUND, "Order not found")
        }
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get order for update",
            )
        }
    };
    let current = detail.order;
    let mut input = StoreOrderInput {
        customer_email: current.customer_email,
        customer_name: current.customer_name,
        customer_phone: current.customer_phone,
        status: current.status,
        subtotal: current.subtotal,
        tax: current.tax,
        shipping_cost: current.shipping_cost,
        total: current.total,
        shipping_address: current.shipping_address,
        notes: current.notes,
        items: Vec::new(),
        marketing_opt_in: false,
    };
    if let Some(value) = req.customer_email {
        input.customer_email = value;
    }
    if let Some(value) = req.customer_name {
        input.customer_name = value;
    }
    if let Some(value) = req.customer_phone {
        input.customer_phone = value;
    }
    if let Some(value) = req.status {
        input.status = value;
    }
    if let Some(value) = req.shipping_address {
        input.shipping_address = value;
    }
    if let Some(value) = req.notes {
        input.notes = value;
    }
    if let Err(error) = service.update(business_id, req.id, input).await {
        return match error {
            StoreOrderError::InvalidStatus => onekit_error_response(
                StatusCode::CONFLICT,
                "Order status transition is not allowed",
            ),
            StoreOrderError::InsufficientStock => {
                onekit_error_response(StatusCode::CONFLICT, "Insufficient stock to confirm order")
            }
            _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update order"),
        };
    }
    json_response(
        StatusCode::OK,
        &UpdateResponse {
            message: "Order updated successfully".to_string(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::SqlxStoreOrderRepository;
    use onion_platform::authorization::EffectiveAccess;

    struct AnyBusiness;

    #[async_trait::async_trait]
    impl onion_platform::tenant::TenantResolver for AnyBusiness {
        async fn resolve_business_id(&self, business: i64, _: i64) -> Result<i64, String> {
            Ok(business)
        }
    }

    #[tokio::test]
    async fn only_business_admins_can_read_customer_details() {
        // Nothing listens here, so a request that gets past the access check fails with a 500.
        let pool = sqlx::mysql::MySqlPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(200))
            .connect_lazy("mysql://root@127.0.0.1:1/none")
            .unwrap();
        let service = Arc::new(StoreOrdersService::new(
            Arc::new(SqlxStoreOrderRepository::new(pool)),
            Arc::new(AnyBusiness),
        ));
        for (is_admin, expected) in [
            (false, StatusCode::FORBIDDEN),
            (true, StatusCode::INTERNAL_SERVER_ERROR),
        ] {
            let user = AuthUser {
                user_id: 1,
                business_id: 1,
                effective_access: Some(EffectiveAccess {
                    is_admin,
                    ..Default::default()
                }),
                ..Default::default()
            };
            for response in [
                list_orders(
                    State(service.clone()),
                    Extension(user.clone()),
                    RawQuery(None),
                )
                .await,
                get_order_detail(
                    State(service.clone()),
                    Extension(user.clone()),
                    RawQuery(Some("id=1".to_string())),
                )
                .await,
            ] {
                assert_eq!(response.status(), expected);
            }
        }
    }
}
