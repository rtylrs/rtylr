use super::{
    json_response, load_page, Api, ApiError, AuthUser, Extension, IntoResponse, Response, State,
    StatusCode,
};
use crate::domain::{ListOrdersRequest, Order, OrderItem};
use axum::extract::RawQuery;
use onion_platform::http::first_query_value;
use serde::{ser::SerializeSeq, Serialize, Serializer};

// The legacy endpoint serializes the domain payload with numeric IDs and explicit zeros.
#[derive(Serialize)]
#[serde(remote = "OrderItem")]
struct ItemPayload {
    id: i64,
    order_id: i64,
    menu_item_id: i64,
    name: String,
    sku: String,
    quantity: f64,
    unit_price: f64,
    discount_pct: f64,
    discount_amount: f64,
    tax_rate: f64,
    total: f64,
    notes: String,
    status: String,
    #[serde(serialize_with = "timestamp")]
    created_at: String,
}

fn timestamp<S: Serializer>(value: &str, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(if value.is_empty() {
        "0001-01-01T00:00:00Z"
    } else {
        value
    })
}
fn paid<S: Serializer>(value: &str, s: S) -> Result<S::Ok, S::Error> {
    if value.is_empty() {
        s.serialize_none()
    } else {
        s.serialize_str(value)
    }
}

#[derive(Serialize)]
#[serde(remote = "Order")]
struct OrderPayload {
    id: i64,
    owner_id: i64,
    session_id: i64,
    table_id: i64,
    location_id: i64,
    order_number: String,
    r#type: String,
    status: String,
    customer_id: i64,
    customer_name: String,
    staff_id: i64,
    subtotal: f64,
    discount_amount: f64,
    tax_amount: f64,
    total: f64,
    payment_method: String,
    payment_status: String,
    amount_paid: f64,
    change_due: f64,
    notes: String,
    kitchen_notes: String,
    #[serde(serialize_with = "timestamp")]
    created_at: String,
    #[serde(serialize_with = "timestamp")]
    updated_at: String,
    #[serde(serialize_with = "paid")]
    paid_at: String,
    #[serde(skip_serializing_if = "Vec::is_empty", serialize_with = "items")]
    items: Vec<OrderItem>,
}
fn items<S: Serializer>(values: &[OrderItem], s: S) -> Result<S::Ok, S::Error> {
    #[derive(Serialize)]
    struct Item<'a>(#[serde(with = "ItemPayload")] &'a OrderItem);
    let mut seq = s.serialize_seq(Some(values.len()))?;
    for value in values {
        seq.serialize_element(&Item(value))?;
    }
    seq.end()
}
#[derive(Serialize)]
struct Entry<'a>(#[serde(with = "OrderPayload")] &'a Order);
#[derive(Serialize)]
struct Page<'a> {
    orders: Vec<Entry<'a>>,
    total: i64,
    has_more: bool,
    page: i64,
    page_size: i64,
}

pub(super) async fn list(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let value = |key: &str| first_query_value(raw.as_deref(), key);
    let number = |key: &str| -> Result<i64, Response> {
        let Some(v) = value(key) else { return Ok(0) };
        v.parse::<i64>().map_err(|e| {
            use std::num::IntErrorKind;
            let reason = match e.kind() {
                IntErrorKind::PosOverflow | IntErrorKind::NegOverflow => "value out of range",
                _ => "invalid syntax",
            };
            ApiError::bad_request(format!(
                "invalid query parameter {key:?}: strconv.ParseInt: parsing {v:?}: {reason}"
            ))
            .into_response()
        })
    };
    let req = ListOrdersRequest {
        session_id: Some(number("session_id")?),
        status: value("status").unwrap_or_default(),
        date_from: value("date_from").unwrap_or_default(),
        date_to: value("date_to").unwrap_or_default(),
        search: value("search").unwrap_or_default(),
        page: number("page")?,
        page_size: number("page_size")?,
    };
    let result = load_page(&api, &user, &req).await?;
    Ok(json_response(
        StatusCode::OK,
        &Page {
            orders: result.orders.iter().map(Entry).collect(),
            total: result.total,
            has_more: result.has_more,
            page: result.page,
            page_size: result.page_size,
        },
    ))
}
pub(super) fn operator(request: &super::Request) -> String {
    request
        .headers()
        .get("x-pos-operator-token")
        .map(|value| value.to_str().unwrap_or("invalid").trim().to_owned())
        .unwrap_or_default()
}
pub(super) async fn resume(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    super::Path(path): super::Path<String>,
    request: super::Request,
) -> Result<Response, Response> {
    use crate::domain::resume::Edit;
    let token = operator(&request);
    let edit: Edit = super::contract_body(request).await?;
    edit.validate()
        .map_err(|msg| ApiError::bad_request(msg).into_response())?;
    let business = api.business(&user, super::can_edit_items(&user)).await?;
    let id = path
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| ApiError::bad_request("Invalid order id").into_response())?;
    let change = crate::application::resume::Change {
        business,
        user: &user,
        id,
        edit,
        token: &token,
        gate: &api.gate,
    };
    api.orders
        .resume(change, api.observer.as_ref())
        .await
        .map_err(|e| failure(e, "Failed to update order"))?;
    #[derive(serde::Serialize)]
    struct Resumed {
        success: bool,
        order_id: i64,
    }
    Ok(json_response(
        StatusCode::OK,
        &Resumed {
            success: true,
            order_id: id,
        },
    ))
}

/// A PIN user with no active place on the roster where they act.
pub const PIN_NOT_HERE: &str = "Your PIN is not set up at this location";

pub(super) fn failure(err: crate::domain::resume::Failure, internal: &str) -> Response {
    use crate::domain::resume::{Failure, Refusal};
    match err {
        Failure::Invalid(msg) => ApiError::bad_request(msg),
        Failure::Cash(msg) => ApiError::bad_request(&format!("Invalid cash line: {msg}")),
        Failure::Conflict(msg) => ApiError::new(StatusCode::CONFLICT, msg),
        Failure::SessionCheck => ApiError::bad_request("Could not verify the register session"),
        Failure::GiftRefund => ApiError::new(
            StatusCode::CONFLICT,
            "Gift card payments cannot be refunded",
        ),
        Failure::ClosedSession => {
            ApiError::bad_request("The register session is not open for this cashier")
        }
        Failure::RefundDrawer => ApiError::new(
            StatusCode::CONFLICT,
            "Open a register at this location to refund cash",
        ),
        Failure::Missing(msg) => ApiError::not_found(msg),
        Failure::Locked => ApiError::new(
            StatusCode::CONFLICT,
            "Order cannot be edited in its current status",
        ),
        Failure::Discount => ApiError::forbidden("You cannot apply discounts"),
        Failure::Limit => ApiError::bad_request("Discount exceeds your allowed limit"),
        Failure::Actor(reason) => match reason {
            Refusal::Expired => {
                ApiError::unauthorized("PIN sign-in has expired: enter your PIN again")
            }
            Refusal::Invalid => ApiError::unauthorized("Invalid PIN sign-in"),
            Refusal::Unavailable => ApiError::unauthorized("PIN sign-in is not accepted here"),
            Refusal::Device => {
                ApiError::forbidden("This device's account has no access to this location")
            }
            Refusal::Location => ApiError::forbidden("PIN sign-in is for another location"),
            Refusal::Denied => ApiError::permission_denied(),
            Refusal::Roster => ApiError::forbidden(PIN_NOT_HERE),
            Refusal::Unchecked => ApiError::internal("Could not check the PIN sign-in"),
        },
        Failure::Setting(msg) => ApiError::forbidden(msg),
        Failure::Prices(missing) => {
            let mut details = serde_json::json!(missing);
            details["code"] = "unresolved_item_price".into();
            details["message"] = "Item price could not be resolved".into();
            return json_response(StatusCode::BAD_REQUEST, &details);
        }
        Failure::Internal | Failure::Duplicate => ApiError::internal(internal),
    }
    .into_response()
}
pub(super) async fn create(
    State(api): State<Api>,
    Extension(user): Extension<AuthUser>,
    request: super::Request,
) -> Result<Response, Response> {
    let sale: crate::domain::resume::RegisterSale = super::contract_body(request).await?;
    if sale.session_id <= 0 {
        return Err(ApiError::bad_request("An open register session is required").into_response());
    }
    sale.edit
        .validate()
        .map_err(|msg| ApiError::bad_request(msg).into_response())?;
    let business = api.business(&user, super::can_edit_items(&user)).await?;
    let (order_id, order_number) = api
        .orders
        .register_sale(business, user.user_id, &sale, true)
        .await
        .map_err(|e| failure(e, "Failed to update order"))?;
    #[derive(Serialize)]
    struct Created {
        order_id: i64,
        order_number: String,
        message: &'static str,
    }
    Ok(json_response(
        StatusCode::OK,
        &Created {
            order_id,
            order_number,
            message: "Order created",
        },
    ))
}
