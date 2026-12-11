//! Orders from `GET /pos/orders`, parsed as leniently as the web's
//! `dashOrderSchema`, plus the status rules of the Orders screen.

use rtylr_api::ApiError;
use serde_json::Value;

pub const PAGE_SIZE: i64 = 50;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OrderItem {
    pub id: String,
    pub name: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub total: Option<f64>,
}

impl OrderItem {
    /// The line total the server sent, else price × quantity.
    pub fn line_total(&self) -> f64 {
        self.total
            .filter(|t| t.is_finite())
            .unwrap_or(self.unit_price * self.quantity)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Order {
    pub id: String,
    pub customer_name: String,
    pub customer_email: String,
    pub status: String,
    pub subtotal: f64,
    pub total: f64,
    pub items: Vec<OrderItem>,
    pub created_at: String,
}

impl Order {
    pub fn customer(&self) -> Option<&str> {
        [&self.customer_name, &self.customer_email]
            .into_iter()
            .find(|s| !s.is_empty())
            .map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OrdersPage {
    pub orders: Vec<Order>,
    pub has_more: bool,
    pub page: i64,
}

fn field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| v.get(*k).filter(|x| !x.is_null()))
}

fn id_string(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// `Number(value)` that keeps only finite results.
fn number(v: Option<&Value>) -> Option<f64> {
    let n = match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if s.trim().is_empty() => None,
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    };
    n.filter(|x| x.is_finite())
}

fn text(v: &Value, keys: &[&str]) -> String {
    field(v, keys)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn parse_item(v: &Value) -> OrderItem {
    let name = [text(v, &["name"]), text(v, &["title"])]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_else(|| "Product".into());
    OrderItem {
        id: id_string(v.get("id")).unwrap_or_default(),
        name,
        quantity: number(field(v, &["quantity"]))
            .or(number(field(v, &["qty"])))
            .unwrap_or(1.0),
        unit_price: number(field(v, &["unitPrice"]))
            .or(number(field(v, &["unit_price"])))
            .or(number(field(v, &["price"])))
            .unwrap_or(0.0),
        total: number(field(v, &["total"])).or(number(field(v, &["line_total"]))),
    }
}

/// One order; `None` when it has no usable id, which fails the whole page
/// just as the web's schema does.
pub fn parse_order(v: &Value) -> Option<Order> {
    let id = id_string(v.get("id"))?;
    let items = field(v, &["items"])
        .or(field(v, &["line_items"]))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(parse_item).collect())
        .unwrap_or_default();
    Some(Order {
        id,
        customer_name: text(v, &["customerName", "customer_name"]),
        customer_email: text(v, &["customerEmail", "customer_email"]),
        status: v
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("pending")
            .to_string(),
        subtotal: number(v.get("subtotal")).unwrap_or(0.0),
        total: number(v.get("total")).unwrap_or(0.0),
        items,
        created_at: text(v, &["createdAt", "created_at"]),
    })
}

fn positive(v: Option<&Value>) -> Option<i64> {
    number(v)
        .filter(|n| n.fract() == 0.0 && *n > 0.0)
        .map(|n| n as i64)
}

/// The response is a bare array or `{ orders, page, page_size, total, has_more }`.
pub fn parse_page(
    body: &Value,
    requested_page: i64,
    page_size: i64,
) -> Result<OrdersPage, ApiError> {
    let raw = match body {
        Value::Array(a) => a.as_slice(),
        _ => body
            .get("orders")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]),
    };
    let orders = raw
        .iter()
        .map(parse_order)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| ApiError::Decode("/pos/orders: order without an id".into()))?;
    let page = positive(body.get("page")).unwrap_or(requested_page);
    let size = positive(field(body, &["page_size", "pageSize"])).unwrap_or(page_size);
    let total = number(body.get("total"))
        .filter(|n| *n >= 0.0)
        .map(|n| n as i64)
        .unwrap_or(orders.len() as i64);
    let has_more = field(body, &["has_more", "hasMore"])
        .and_then(Value::as_bool)
        .unwrap_or(page * size < total);
    Ok(OrdersPage {
        orders,
        has_more,
        page,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    All,
    Pending,
    InProgress,
    Completed,
}

pub fn bucket(status: &str) -> Option<Bucket> {
    match status {
        "pending" => Some(Bucket::Pending),
        "confirmed" | "preparing" | "ready" | "served" | "held" => Some(Bucket::InProgress),
        "paid" | "completed" | "cancelled" | "refunded" | "voided" => Some(Bucket::Completed),
        _ => None,
    }
}

pub fn in_bucket(order: &Order, tab: Bucket) -> bool {
    tab == Bucket::All || bucket(&order.status) == Some(tab)
}

/// The forward step offered in the order panel, with its label key.
pub fn next_status(status: &str) -> Option<(&'static str, &'static str)> {
    match status {
        "pending" => Some(("confirmed", "desktopMenus.orders.confirm")),
        "confirmed" => Some(("preparing", "desktopMenus.orders.startPreparing")),
        "preparing" => Some(("ready", "desktopMenus.orders.markReady")),
        "ready" => Some(("served", "desktopMenus.orders.markServed")),
        _ => None,
    }
}

pub fn can_cancel(status: &str) -> bool {
    matches!(status, "pending" | "confirmed" | "preparing" | "ready")
}

#[cfg(test)]
mod tests {
    use super::{
        bucket, can_cancel, in_bucket, next_status, parse_order, parse_page, Bucket, OrderItem,
    };
    use serde_json::json;

    #[test]
    fn parses_both_casings_and_defaults() {
        let o = parse_order(&json!({
            "id": 12, "customer_email": "a@b.c", "subtotal": "9.5", "total": 10,
            "line_items": [{ "title": "Tea", "qty": "2", "unit_price": 2.5 }, { "price": 1, "line_total": 7 }]
        }))
        .unwrap();
        assert_eq!(o.id, "12");
        assert_eq!(o.status, "pending");
        assert_eq!(o.customer(), Some("a@b.c"));
        assert_eq!((o.subtotal, o.total), (9.5, 10.0));
        assert_eq!(o.items[0].name, "Tea");
        assert_eq!(o.items[0].line_total(), 5.0);
        assert_eq!(o.items[1].name, "Product");
        assert_eq!(o.items[1].line_total(), 7.0);
        assert!(parse_order(&json!({ "status": "paid" })).is_none());
    }

    #[test]
    fn page_metadata_and_failures() {
        let p = parse_page(
            &json!({ "orders": [{ "id": "a" }], "page": 2, "page_size": 1, "total": 3 }),
            1,
            50,
        )
        .unwrap();
        assert_eq!((p.page, p.has_more), (2, true));
        let p = parse_page(&json!([{ "id": "a" }]), 1, 50).unwrap();
        assert!(!p.has_more);
        let p = parse_page(&json!({ "orders": [], "hasMore": true }), 3, 50).unwrap();
        assert_eq!((p.page, p.has_more), (3, true));
        assert!(parse_page(&json!({ "orders": [{ "total": 1 }] }), 1, 50).is_err());
    }

    #[test]
    fn status_rules() {
        assert_eq!(bucket("held"), Some(Bucket::InProgress));
        assert_eq!(bucket("refunded"), Some(Bucket::Completed));
        assert_eq!(bucket("weird"), None);
        let o = parse_order(&json!({ "id": 1, "status": "weird" })).unwrap();
        assert!(in_bucket(&o, Bucket::All) && !in_bucket(&o, Bucket::Pending));
        assert_eq!(next_status("ready").map(|n| n.0), Some("served"));
        assert_eq!(next_status("served"), None);
        assert!(can_cancel("preparing") && !can_cancel("served"));
        assert_eq!(
            OrderItem {
                quantity: 3.0,
                unit_price: 2.0,
                total: None,
                ..Default::default()
            }
            .line_total(),
            6.0
        );
    }
}
