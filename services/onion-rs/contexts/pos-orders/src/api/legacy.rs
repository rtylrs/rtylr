use super::{
    json_response, load_page, Api, ApiError, AuthUser, Extension, IntoResponse, Response, State,
    StatusCode,
};
use crate::domain::{ListOrdersRequest, Order, OrderItem};
use axum::extract::RawQuery;
use onion_platform::http::first_query_value;
use serde::{ser::SerializeSeq, Serialize, Serializer};

// The legacy endpoint serializes the Go domain payload with numeric IDs and explicit zeros.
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
