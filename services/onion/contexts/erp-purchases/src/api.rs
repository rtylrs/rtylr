use crate::{
    application::Purchases,
    domain::{Actor, Error},
    wire::*,
};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, patch, post, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_ERP,
    http::{
        contract_body, contract_optional_body, first_query_value, json_response,
        onekit_error_response, parse_query_i32, ContractChecks,
    },
};
use std::sync::Arc;
pub fn router(s: Arc<Purchases>) -> Router {
    Router::new()
        .route(
            "/erp/purchase-order/v1/purchase-orders",
            get(list).post(create),
        )
        .route("/erp/purchase-order/v1/purchase-orders/{id}", get(read))
        .route(
            "/erp/purchase-order/v1/purchase-orders/{id}/history",
            get(history),
        )
        .route(
            "/erp/purchase-order/v1/purchase-orders/{id}/items",
            put(replace_items),
        )
        .route(
            "/erp/purchase-order/v1/purchase-orders/{id}/approve",
            post(approve),
        )
        .route(
            "/erp/purchase-order/v1/purchase-orders/{id}/status",
            patch(status),
        )
        .with_state(s)
}
async fn caller<'a>(s: &Purchases, u: &'a AuthUser, p: &str) -> Result<Actor<'a>, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_ERP, p) {
        return Err(denied());
    }
    let business = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())?;
    Ok(Actor {
        business,
        id: u.user_id,
        ip: &u.ip,
    })
}
fn failure(e: Error, msg: &str, approve: bool) -> Response {
    use onion_erp_stock_transfers::infrastructure::adjustment::Error as Stock;
    let (code, detail) = match e {
        Error::Missing => (StatusCode::NOT_FOUND, "Purchase order not found"),
        Error::CurrencyDisabled => (
            StatusCode::FORBIDDEN,
            "Foreign currency purchase orders are not enabled",
        ),
        Error::Reference => (
            StatusCode::NOT_FOUND,
            "purchase order reference not found in business",
        ),
        Error::SelfApproval => (
            StatusCode::FORBIDDEN,
            "Whoever created or last edited a purchase order cannot approve it",
        ),
        Error::TooLarge => (
            StatusCode::BAD_REQUEST,
            "invalid purchase order: the order total is too large",
        ),
        Error::NotDraft => (
            StatusCode::CONFLICT,
            "Only draft purchase orders can be edited",
        ),
        Error::Approved => (StatusCode::CONFLICT, "Purchase order is already approved"),
        Error::Received => (
            StatusCode::CONFLICT,
            "Received purchase orders cannot be reopened",
        ),
        Error::Invalid => (
            StatusCode::CONFLICT,
            if approve {
                "Purchase order cannot be approved from its current status"
            } else {
                "The purchase order cannot move to that status"
            },
        ),
        Error::Stock(Stock::Warehouse) => (StatusCode::NOT_FOUND, "Warehouse not found"),
        Error::Stock(Stock::Insufficient) => (StatusCode::CONFLICT, "Insufficient stock"),
        Error::Quantity(reason) => return bad(&format!("invalid received quantity: {reason}")),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, msg),
    };
    onekit_error_response(code, detail)
}
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
async fn list(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let q = q.as_deref();
    let page = parse_query_i32(q, "page")?.max(1);
    let size = parse_query_i32(q, "page_size")?;
    let status = first_query_value(q, "status").unwrap_or_default();
    let a = caller(&s, &u, "erp:purchasing:view").await?;
    let page = s
        .store
        .list(
            a.business,
            &status,
            page,
            if size < 1 { 50 } else { size.min(500) },
        )
        .await
        .map_err(|_| {
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list purchase orders",
            )
        })?;
    Ok(json_response(StatusCode::OK, &page))
}
async fn read(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let a = caller(&s, &u, "erp:purchasing:view").await?;
    let detail = s
        .store
        .view(a.business, id)
        .await
        .map_err(|e| failure(e, "Failed to get purchase order", false))?;
    Ok(json_response(StatusCode::OK, &detail))
}
async fn history(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let a = caller(&s, &u, "erp:purchasing:view").await?;
    let history = s
        .store
        .history(a.business, id)
        .await
        .map_err(|e| failure(e, "Failed to get purchase order history", false))?;
    Ok(json_response(StatusCode::OK, &history))
}
/// Refuses lines the order columns cannot hold, which MySQL would otherwise reject as a
/// server error: quantities above DECIMAL(10,3), costs and totals above DECIMAL(10,2).
fn check_line_sizes(items: &[CreatePurchaseOrderItemRequest], tax: f64) -> Result<(), Response> {
    const MONEY: f64 = 99_999_999.99;
    let mut subtotal = 0.;
    for line in items {
        let quantity = (line.quantity_ordered * 1000.).round() / 1000.;
        let cost = (line.unit_cost * 100.).round() / 100.;
        let total = (quantity * cost * 100.).round() / 100.;
        if quantity > 9_999_999.999 || cost > MONEY || total > MONEY {
            return Err(bad(
                "invalid purchase order: an item quantity or cost is too large",
            ));
        }
        subtotal += total;
    }
    if subtotal + tax > MONEY {
        return Err(bad("invalid purchase order: the order total is too large"));
    }
    Ok(())
}
async fn replace_items(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<ReplacePurchaseOrderItemsBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(f) = &body {
        let mut nested = ContractChecks::default();
        nested.min_items("items", f.items.len(), 1);
        for item in &f.items {
            let mut line = ContractChecks::default();
            line.required_positive("product_id", item.product_id);
            line.required_nonnegative("quantity_ordered", Some(item.quantity_ordered));
            line.required_nonnegative("unit_cost", Some(item.unit_cost));
            nested.nested("items", line);
        }
        checks.nested("body", nested);
    }
    checks.finish()?;
    let a = caller(&s, &u, "erp:purchasing:create").await?;
    let f = body.ok_or_else(|| bad("Items are required"))?;
    if f.items.len() > 500 {
        return Err(bad("invalid purchase order: at most 500 items"));
    }
    // Quantities are stored to 3 places: anything smaller would be stored as zero.
    if f.items.iter().any(|i| i.quantity_ordered < 0.001) {
        return Err(bad(
            "invalid purchase order: item quantity must be at least 0.001",
        ));
    }
    check_line_sizes(&f.items, 0.)?;
    let changed = s
        .store
        .replace_items(&a, id, &f.items)
        .await
        .map_err(|e| failure(e, "Failed to update purchase order lines", false))?;
    if changed {
        s.invalidate(a.business).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &ReplacePurchaseOrderItemsResponse {
            message: "Purchase order lines updated successfully".into(),
        },
    ))
}
async fn create(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let mut f: CreatePurchaseOrderRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("supplier_id", f.supplier_id);
    checks.required("po_number", &f.po_number);
    checks.required_nonnegative("tax_amount", Some(f.tax_amount));
    checks.required("expected_delivery", &f.expected_delivery);
    checks.min_items("items", f.items.len(), 1);
    for item in &f.items {
        let mut line = ContractChecks::default();
        line.required_positive("product_id", item.product_id);
        line.required_nonnegative("quantity_ordered", Some(item.quantity_ordered));
        line.required_nonnegative("unit_cost", Some(item.unit_cost));
        checks.nested("items", line);
    }
    checks.finish()?;
    let a = caller(&s, &u, "erp:purchasing:create").await?;
    if f.expected_delivery.len() != 10
        || chrono::NaiveDate::parse_from_str(&f.expected_delivery, "%Y-%m-%d").is_err()
    {
        return Err(bad("expected_delivery must be in YYYY-MM-DD format"));
    }
    f.po_number = f.po_number.trim().to_owned();
    if f.po_number.is_empty() {
        return Err(bad(
            "invalid purchase order: purchase order number is required",
        ));
    }
    // The cap that editing a draft applies, so every new draft can still be edited.
    if f.items.len() > 500 {
        return Err(bad("invalid purchase order: at most 500 items"));
    }
    // Quantities are stored to 3 places: anything smaller would be stored as zero.
    if f.items.iter().any(|i| i.quantity_ordered < 0.001) {
        return Err(bad(
            "invalid purchase order: item quantity must be at least 0.001",
        ));
    }
    check_line_sizes(&f.items, f.tax_amount)?;
    let purchase_order_id = s
        .store
        .create(&a, f)
        .await
        .map_err(|e| failure(e, "Failed to create purchase order", false))?;
    s.invalidate(a.business).await;
    Ok(json_response(
        StatusCode::OK,
        &CreatePurchaseOrderResponse {
            purchase_order_id,
            message: "Purchase order created successfully".into(),
        },
    ))
}
async fn approve(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let id = path(&raw)?;
    let actor = caller(&s, &u, "erp:purchasing:approve").await?;
    s.change(
        actor,
        id,
        UpdatePurchaseOrderStatusBody {
            status: "approved".into(),
            ..Default::default()
        },
        true,
    )
    .await
    .map_err(|e| failure(e, "Failed to approve purchase order", true))?;
    Ok(json_response(
        StatusCode::OK,
        &ApprovePurchaseOrderResponse {
            message: "Purchase order approved successfully".into(),
        },
    ))
}
async fn status(
    State(s): State<Arc<Purchases>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    req: Request,
) -> Result<Response, Response> {
    let body: Option<Box<UpdatePurchaseOrderStatusBody>> =
        contract_optional_body(req).await?.map(Box::new);
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(f) = &body {
        let mut body = ContractChecks::default();
        body.required("status", &f.status);
        if f.warehouse_id.is_some() {
            body.required_positive("warehouse_id", f.warehouse_id)
        }
        checks.nested("body", body);
    }
    checks.finish()?;
    // Approving here asks for what the approve route asks for, so this route cannot skip
    // the approval permission or the rule against approving lines you wrote.
    let approving = body.as_ref().is_some_and(|f| f.status == "approved");
    let permission = if approving {
        "erp:purchasing:approve"
    } else {
        "erp:purchasing:create"
    };
    let actor = caller(&s, &u, permission).await?;
    let f = body.ok_or_else(|| bad("Status is required"))?;
    if !matches!(
        f.status.as_str(),
        "draft" | "sent" | "approved" | "partial" | "received" | "cancelled"
    ) {
        return Err(bad(
            "Invalid status. Must be one of: draft, sent, approved, partial, received, cancelled",
        ));
    }
    let msg = if f.status == "received" {
        "Failed to receive purchase order"
    } else {
        "Failed to update purchase order status"
    };
    s.change(actor, id, *f, approving)
        .await
        .map_err(|e| failure(e, msg, approving))?;
    Ok(json_response(
        StatusCode::OK,
        &UpdatePurchaseOrderStatusResponse {
            message: "Purchase order status updated successfully".into(),
        },
    ))
}
#[cfg(test)]
mod edit_tests;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod read_tests;
