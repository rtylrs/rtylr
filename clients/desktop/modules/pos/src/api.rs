//! Transport the generated clients cannot express, and payload builders.
//!
//! The payment and stock-transfer routes require an `Idempotency-Key` header
//! (the server answers 428 without it) and the shared `Client` has no
//! per-request headers, so those two POSTs, plus CreateOrder (whose error
//! body names the items it could not price), go through [`send_raw`]: the same
//! bearer token and pinned business, one refresh-and-retry on 401.

use crate::model::Cart;
use crate::queue::{CashAction, CashPayload, CurrencyCount, OfflineTender, Replayer, SwapPayload};
use rtylr_api::contracts::pos::cash::v1::{
    CashAdjustRequest, CashDropRequest, CashPickupRequest, CashServiceClient,
    CreateCurrencySwapRequest, CreateRegisterEntryRequest,
};
use rtylr_api::contracts::pos::orders::v1::{CreateOrderItemInput, CreateOrderRequest};
use rtylr_api::contracts::pos::session::v1::SessionServiceClient;
use rtylr_api::{ApiError, Body, Client, Int64, Method, BUSINESS_ID_HEADER};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(concat!("rtylr-desktop-pos/", env!("CARGO_PKG_VERSION")))
            .build()
            .into()
    })
}

pub struct RawFailure {
    pub error: ApiError,
    pub body: Vec<u8>,
}

fn message_of(bytes: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    ["message", "error", "detail"].iter().find_map(|k| {
        v.get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

fn attempt(
    client: &Client,
    path: &str,
    body: &Value,
    headers: &[(&str, String)],
) -> Result<(u16, Vec<u8>), ApiError> {
    let url = format!("{}{}", client.base_url(), path);
    let mut req = agent().post(&url).header("Accept", "application/json");
    if let Some(t) = client.tokens() {
        req = req.header("Authorization", &format!("Bearer {}", t.access));
        if let Some(b) = client.pinned_business_id() {
            req = req.header(BUSINESS_ID_HEADER, &b.to_string());
        }
    }
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    let mut resp = req
        .send_json(body)
        .map_err(|e| ApiError::Network(e.to_string()))?;
    let status = resp.status().as_u16();
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| ApiError::Network(e.to_string()))?;
    Ok((status, bytes))
}

/// POSTs JSON with extra headers. A 401 refreshes the session through the
/// shared client (a cheap authenticated GET) and retries once.
pub fn send_raw(
    client: &Client,
    path: &str,
    body: &Value,
    headers: &[(&str, String)],
) -> Result<Vec<u8>, RawFailure> {
    let fail = |error| RawFailure {
        error,
        body: vec![],
    };
    let (mut status, mut bytes) = attempt(client, path, body, headers).map_err(fail)?;
    if status == 401 && client.tokens().is_some() {
        client
            .send_bytes(Method::Get, "/hub/user/v1/users/me", &[], Body::None)
            .map_err(fail)?;
        (status, bytes) = attempt(client, path, body, headers).map_err(fail)?;
    }
    if (200..300).contains(&status) {
        return Ok(bytes);
    }
    let message = message_of(&bytes);
    let error = match status {
        403 => ApiError::Forbidden(message),
        404 => ApiError::NotFound(message),
        _ => ApiError::Http { status, message },
    };
    Err(RawFailure { error, body: bytes })
}

/// The `ProcessPayment` body for a tender. A cash sale taken in more than
/// one currency carries its lines and the till's rate for the drawer's
/// currency; any other sale is paid exactly as before.
pub fn payment_body(order_id: i64, tender: &OfflineTender) -> Value {
    let mut body = json!({
        "order_id": order_id.to_string(),
        "payment_method": tender.payment_method,
        "amount_paid": tender.amount_paid,
    });
    if !tender.cash_tendered.is_empty() {
        body["cash_tendered"] = json!(tender.cash_tendered);
        if !tender.change_given.is_empty() {
            body["change_given"] = json!(tender.change_given);
        }
        if let Some(rate) = &tender.order_exchange_rate {
            body["order_exchange_rate"] = json!(rate);
        }
    }
    body
}

/// `ProcessPayment` under an idempotency key minted once per user action.
pub fn charge(
    client: &Client,
    order_id: i64,
    tender: &OfflineTender,
    key: &str,
) -> Result<(), ApiError> {
    let body = payment_body(order_id, tender);
    send_raw(
        client,
        &format!("/pos/orders/payments/v1/orders/{order_id}/payment"),
        &body,
        &[("Idempotency-Key", key.to_string())],
    )
    .map(|_| ())
    .map_err(|f| f.error)
}

pub fn transfer_stock(client: &Client, body: &Value, key: &str) -> Result<(), ApiError> {
    send_raw(
        client,
        "/pos/stock/v1/transfer",
        body,
        &[("Idempotency-Key", key.to_string())],
    )
    .map(|_| ())
    .map_err(|f| f.error)
}

/// Items the server could not price, from a structured error body.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Unpriced {
    pub menu_item_ids: Vec<i64>,
    pub combo_ids: Vec<i64>,
    pub modifier_ids: Vec<i64>,
}

impl Unpriced {
    pub fn from_body(bytes: &[u8]) -> Option<Self> {
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let ids = |key: &str| -> Vec<i64> {
            let mut out: Vec<i64> = v
                .get(key)
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|x| {
                            x.as_i64()
                                .or_else(|| x.as_str().and_then(|s| s.trim().parse().ok()))
                        })
                        .filter(|n| *n > 0)
                        .collect()
                })
                .unwrap_or_default();
            out.dedup();
            out
        };
        let u = Self {
            menu_item_ids: ids("failing_menu_item_ids"),
            combo_ids: ids("failing_combo_ids"),
            modifier_ids: ids("failing_modifier_ids"),
        };
        (!u.menu_item_ids.is_empty() || !u.combo_ids.is_empty() || !u.modifier_ids.is_empty())
            .then_some(u)
    }

    /// Cart lines the ids refer to.
    pub fn lines(&self, cart: &Cart) -> Vec<String> {
        cart.items
            .iter()
            .filter(|l| match l.combo_id {
                Some(c) => self.combo_ids.contains(&c),
                None => self.menu_item_ids.contains(&l.product_id),
            } || l.modifiers.iter().any(|m| self.modifier_ids.contains(&m.id)))
            .map(|l| l.line_id.clone())
            .collect()
    }
}

#[derive(Debug, Clone)]
pub enum CreateError {
    Unpriced(Unpriced),
    Api(ApiError),
}

impl CreateError {
    pub fn api(&self) -> Option<&ApiError> {
        match self {
            CreateError::Api(e) => Some(e),
            CreateError::Unpriced(_) => None,
        }
    }
}

fn create_result(r: Result<Vec<u8>, RawFailure>) -> Result<(i64, Option<String>), CreateError> {
    match r {
        Ok(bytes) => {
            let v: Value = serde_json::from_slice(&bytes)
                .map_err(|e| CreateError::Api(ApiError::Decode(e.to_string())))?;
            let id = v
                .get("order_id")
                .and_then(|x| {
                    x.as_i64()
                        .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                })
                .filter(|n| *n > 0)
                .ok_or_else(|| CreateError::Api(ApiError::Decode("no order id".into())))?;
            let number = v
                .get("order_number")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok((id, number))
        }
        Err(f) => Err(match Unpriced::from_body(&f.body) {
            Some(u) => CreateError::Unpriced(u),
            None => CreateError::Api(f.error),
        }),
    }
}

/// CreateOrder (or the compat route for combos/modifiers) → `(id, number)`.
pub fn create_order(
    client: &Client,
    req: &CreateOrderRequest,
    compat: Option<&Value>,
) -> Result<(i64, Option<String>), CreateError> {
    match compat {
        Some(body) => create_result(send_raw(client, "/pos/orders/compat", body, &[])),
        None => {
            let body = serde_json::to_value(req)
                .map_err(|e| CreateError::Api(ApiError::Encode(e.to_string())))?;
            create_result(send_raw(client, "/pos/orders/v1/orders", &body, &[]))
        }
    }
}

pub struct OrderContext {
    pub location_id: i64,
    pub session_id: i64,
    pub table_id: Option<i64>,
    pub payment_method: String,
}

pub fn create_order_request(cart: &Cart, ctx: &OrderContext) -> CreateOrderRequest {
    CreateOrderRequest {
        customer_id: Int64(cart.customer_id.unwrap_or(0)),
        customer_name: cart.customer_name.clone().unwrap_or_default(),
        items: cart
            .items
            .iter()
            .map(|l| CreateOrderItemInput {
                discount_pct: l.discount_pct,
                menu_item_id: Int64(l.product_id),
                name: l.name.clone(),
                notes: l.notes.clone(),
                quantity: l.quantity as f64,
                sku: l.sku.clone(),
                tax_rate: l.tax_rate,
                unit_price: l.unit_price,
            })
            .collect(),
        kitchen_notes: cart.kitchen_notes.clone(),
        location_id: Int64(ctx.location_id),
        notes: cart.notes.clone(),
        payment_method: ctx.payment_method.clone(),
        session_id: Int64(ctx.session_id),
        table_id: Int64(ctx.table_id.unwrap_or(0)),
        r#type: cart.order_type.wire().into(),
    }
}

/// The compat body (`/pos/orders/compat`, `/pos/orders/{id}/resume`), which
/// carries combos, modifier ids and flat line discounts.
pub fn compat_body(cart: &Cart, ctx: &OrderContext, order_id: Option<i64>) -> Value {
    let items: Vec<Value> = cart
        .items
        .iter()
        .map(|l| {
            let mut item = json!({
                "modifier_ids": l.modifiers.iter().map(|m| m.id).collect::<Vec<_>>(),
                "name": l.name,
                "sku": l.sku,
                "quantity": l.quantity,
                "unit_price": l.unit_price,
                "discount_pct": l.discount_pct.clamp(0.0, 100.0),
                "discount_amount": l.discount_amount.max(0.0),
                "tax_rate": l.tax_rate,
                "notes": l.notes,
            });
            match l.combo_id {
                Some(c) => item["combo_id"] = json!(c),
                None => item["menu_item_id"] = json!(l.product_id),
            }
            item
        })
        .collect();
    let mut body = json!({
        "session_id": ctx.session_id,
        "table_id": ctx.table_id.unwrap_or(0),
        "location_id": ctx.location_id,
        "type": cart.order_type.wire(),
        "customer_id": cart.customer_id.unwrap_or(0),
        "customer_name": cart.customer_name.clone().unwrap_or_default(),
        "payment_method": ctx.payment_method,
        "notes": cart.notes,
        "kitchen_notes": cart.kitchen_notes,
        "items": items,
    });
    if let Some(id) = order_id {
        body["order_id"] = json!(id);
    }
    body
}

/// Saves the current cart onto a resumed server order before charging it.
pub fn persist_resumed(client: &Client, order_id: i64, body: &Value) -> Result<(), ApiError> {
    let res = rtylr_api::contracts::pos::compat::v1::CompatibilityServiceClient(client)
        .resume_order(order_id, body)?;
    if res.get("success").and_then(Value::as_bool) == Some(true) {
        Ok(())
    } else {
        Err(ApiError::Http {
            status: 500,
            message: res
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }
}

/// The live server, for replaying the offline queues.
pub struct LiveReplayer(pub Client);

impl Replayer for LiveReplayer {
    fn create_order(&self, order: &CreateOrderRequest) -> Result<i64, ApiError> {
        let body = serde_json::to_value(order).map_err(|e| ApiError::Encode(e.to_string()))?;
        match create_result(send_raw(&self.0, "/pos/orders/v1/orders", &body, &[])) {
            Ok((id, _)) => Ok(id),
            Err(CreateError::Api(e)) => Err(e),
            Err(CreateError::Unpriced(_)) => Err(ApiError::Http {
                status: 422,
                message: Some(rtylr_core::t("desktopPos.payment.unpricedTitle")),
            }),
        }
    }

    fn charge(&self, order_id: i64, tender: &OfflineTender, key: &str) -> Result<(), ApiError> {
        charge(&self.0, order_id, tender, key)
    }

    fn cash(&self, action: CashAction, p: &CashPayload) -> Result<(), ApiError> {
        cash(&self.0, action, p)
    }

    fn close_session(
        &self,
        session_id: i64,
        closing_float: f64,
        counts: &[CurrencyCount],
    ) -> Result<(), ApiError> {
        SessionServiceClient(&self.0)
            .close_session(
                session_id,
                &close_session_body(session_id, closing_float, counts),
            )
            .map(|_| ())
    }
}

/// The close request: the count in the session's own currency, then the
/// count of each other currency the cashier counted.
pub fn close_session_body(session_id: i64, closing_float: f64, counts: &[CurrencyCount]) -> Value {
    let mut body = json!({ "id": session_id.to_string(), "closing_float": closing_float });
    if !counts.is_empty() {
        body["counts"] = json!(counts);
    }
    body
}

/// The Register entry type each cash action is stored as.
pub fn register_entry_type(action: CashAction) -> &'static str {
    match action {
        CashAction::Drop => "drop",
        CashAction::PaidOut => "cash_out",
        CashAction::PaidIn => "cash_in",
        // A swap is sent whole to its own route; the side leaving the drawer
        // is stored as this type.
        CashAction::Swap => "swap_out",
    }
}

pub fn currency_swap_request(p: &CashPayload, swap: &SwapPayload) -> CreateCurrencySwapRequest {
    CreateCurrencySwapRequest {
        swap_key: swap.swap_key.clone(),
        branch_id: Int64(p.branch_id),
        session_id: Int64(p.session_id),
        terminal_id: (p.terminal_id > 0).then_some(Int64(p.terminal_id)),
        out_currency: swap.out_currency.clone(),
        out_amount: swap.out_amount,
        out_exchange_rate: swap
            .out_exchange_rate
            .clone()
            .filter(|r| !r.trim().is_empty()),
        in_currency: swap.in_currency.clone(),
        in_amount: swap.in_amount,
        in_exchange_rate: swap
            .in_exchange_rate
            .clone()
            .filter(|r| !r.trim().is_empty()),
        reason: (!p.reason.trim().is_empty()).then(|| p.reason.clone()),
        occurred_at: p.occurred_at.clone(),
        // The native POS has no PIN sign-in wired yet.
        operator_token: None,
    }
}

pub fn register_entry_request(
    action: CashAction,
    p: &CashPayload,
    client_entry_id: &str,
) -> CreateRegisterEntryRequest {
    CreateRegisterEntryRequest {
        amount: p.amount,
        // The native POS has no receipt photo picker yet.
        attachment_url: None,
        branch_id: Int64(p.branch_id),
        // The native Register records no expenses yet, so no Finance category.
        category_id: None,
        client_entry_id: client_entry_id.to_string(),
        currency: p.currency.clone().filter(|c| !c.trim().is_empty()),
        // The native Register records no customer payments or deposits yet.
        customer_id: None,
        description: None,
        exchange_rate: p.exchange_rate.clone().filter(|r| !r.trim().is_empty()),
        // The native POS has no reason picker yet.
        note: None,
        occurred_at: p.occurred_at.clone(),
        // The native POS has no PIN sign-in wired yet, so its entries are
        // recorded under the device account until it sends a PIN token.
        operator_token: None,
        payment_method: None,
        reason: (!p.reason.trim().is_empty()).then(|| p.reason.clone()),
        receipt_name: None,
        reference_number: None,
        session_id: Int64(p.session_id),
        source: None,
        terminal_id: (p.terminal_id > 0).then_some(Int64(p.terminal_id)),
        r#type: register_entry_type(action).to_string(),
    }
}

/// A queued swap without its two sides, or one sent down an entry route.
fn swap_route_error() -> ApiError {
    ApiError::Encode("a currency swap goes to its own route".into())
}

pub fn cash(client: &Client, action: CashAction, p: &CashPayload) -> Result<(), ApiError> {
    let c = CashServiceClient(client);
    if action == CashAction::Swap {
        let swap = p.swap.as_ref().ok_or_else(swap_route_error)?;
        return c
            .create_currency_swap(&currency_swap_request(p, swap))
            .map(|_| ());
    }
    if let Some(id) = p.client_entry_id.as_deref() {
        return c
            .create_register_entry(&register_entry_request(action, p, id))
            .map(|_| ());
    }
    let (branch_id, terminal_id, session_id, employee_id) = (
        Int64(p.branch_id),
        Int64(p.terminal_id),
        Int64(p.session_id),
        Int64(p.employee_id),
    );
    let (amount, reason) = (p.amount, p.reason.clone());
    match action {
        CashAction::Drop => c
            .cash_drop(&CashDropRequest {
                amount,
                branch_id,
                employee_id,
                reason,
                session_id,
                terminal_id,
            })
            .map(|_| ()),
        CashAction::PaidOut => c
            .cash_pickup(&CashPickupRequest {
                amount,
                branch_id,
                employee_id,
                reason,
                session_id,
                terminal_id,
            })
            .map(|_| ()),
        CashAction::PaidIn => c
            .cash_adjust(&CashAdjustRequest {
                amount,
                branch_id,
                employee_id,
                reason,
                session_id,
                terminal_id,
            })
            .map(|_| ()),
        CashAction::Swap => Err(swap_route_error()),
    }
}

/// `https://rennili.rtylr.com/t/<token>` for a counter order, or `None` when
/// the venue does not page counter orders or the ticket could not be opened.
pub fn counter_ticket_url(client: &Client, order_id: i64) -> Option<String> {
    let res = rtylr_api::contracts::pager::v1::PagerServiceClient(client)
        .open_order_ticket(order_id, &json!({ "order_id": order_id.to_string() }))
        .ok()?;
    let token = res.public_token.trim();
    if token.is_empty()
        || !token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c))
    {
        return None;
    }
    Some(format!("https://rennili.rtylr.com/t/{token}"))
}

#[cfg(test)]
mod tests {
    use super::{compat_body, create_order_request, payment_body, OrderContext, Unpriced};
    use crate::model::{Cart, LineModifier, ProductInput};
    use crate::queue::{CashLine, OfflineTender};

    #[test]
    fn unpriced_ids_map_back_to_cart_lines() {
        let mut cart = Cart::default();
        cart.add(ProductInput {
            product_id: 5,
            name: "A".into(),
            quantity: 1,
            ..Default::default()
        });
        cart.add(ProductInput {
            product_id: 6,
            name: "B".into(),
            quantity: 1,
            combo_id: Some(6),
            ..Default::default()
        });
        cart.add(ProductInput {
            product_id: 7,
            name: "C".into(),
            quantity: 1,
            ..Default::default()
        });
        let u = Unpriced::from_body(
            br#"{"error":"x","failing_menu_item_ids":["5"],"failing_combo_ids":[6]}"#,
        )
        .expect("ids");
        assert_eq!(u.lines(&cart).len(), 2);
        assert!(Unpriced::from_body(br#"{"error":"x"}"#).is_none());
    }

    #[test]
    fn payloads_carry_lines_and_context() {
        let mut cart = Cart::default();
        cart.add(ProductInput {
            product_id: 5,
            name: "A".into(),
            unit_price: 2.0,
            quantity: 2,
            tax_rate: 10.0,
            modifiers: vec![LineModifier {
                id: 3,
                name: "x".into(),
                price_delta: 1.0,
            }],
            ..Default::default()
        });
        let ctx = OrderContext {
            location_id: 1,
            session_id: 9,
            table_id: None,
            payment_method: "cash".into(),
        };
        let req = create_order_request(&cart, &ctx);
        assert_eq!(req.items[0].quantity, 2.0);
        assert_eq!(req.session_id.get(), 9);
        let body = compat_body(&cart, &ctx, Some(77));
        assert_eq!(body["items"][0]["modifier_ids"][0], 3);
        assert_eq!(body["items"][0]["menu_item_id"], 5);
        assert_eq!(body["order_id"], 77);
    }

    fn sample_cash(client_entry_id: Option<&str>) -> crate::queue::CashPayload {
        crate::queue::CashPayload {
            branch_id: 4,
            terminal_id: 0,
            session_id: 10,
            employee_id: 1,
            amount: 7.5,
            reason: "Ice".into(),
            client_entry_id: client_entry_id.map(str::to_string),
            occurred_at: Some("2026-12-12T08:00:00Z".into()),
            currency: None,
            exchange_rate: None,
            swap: None,
        }
    }

    #[test]
    fn paid_out_and_paid_in_become_cash_out_and_cash_in() {
        use crate::queue::CashAction;
        assert_eq!(super::register_entry_type(CashAction::PaidOut), "cash_out");
        assert_eq!(super::register_entry_type(CashAction::PaidIn), "cash_in");
        assert_eq!(super::register_entry_type(CashAction::Drop), "drop");
    }

    #[test]
    fn register_entry_request_keeps_the_entry_id_and_time() {
        let p = sample_cash(Some("entry-0001"));
        let req =
            super::register_entry_request(crate::queue::CashAction::PaidOut, &p, "entry-0001");
        assert_eq!(req.client_entry_id, "entry-0001");
        assert_eq!(req.r#type, "cash_out");
        assert_eq!(req.occurred_at.as_deref(), Some("2026-12-12T08:00:00Z"));
        assert!(req.terminal_id.is_none(), "terminal 0 means none");
        assert_eq!(req.reason.as_deref(), Some("Ice"));
    }

    #[test]
    fn queue_files_written_before_entry_ids_still_load() {
        let old = r#"{"branch_id":4,"terminal_id":2,"session_id":10,"employee_id":1,"amount":5.0,"reason":"Milk"}"#;
        let p: crate::queue::CashPayload = serde_json::from_str(old).expect("old payload loads");
        assert!(p.client_entry_id.is_none());
        assert!(p.currency.is_none() && p.exchange_rate.is_none());
    }

    #[test]
    fn register_entry_request_carries_the_currency_and_the_tills_rate() {
        let mut p = sample_cash(Some("entry-0002"));
        p.amount = 1.005;
        p.currency = Some("KWD".into());
        p.exchange_rate = Some("0.307".into());
        let req =
            super::register_entry_request(crate::queue::CashAction::PaidOut, &p, "entry-0002");
        assert_eq!(req.currency.as_deref(), Some("KWD"));
        assert_eq!(req.exchange_rate.as_deref(), Some("0.307"));
        assert_eq!(req.amount, 1.005);

        let plain = super::register_entry_request(
            crate::queue::CashAction::Drop,
            &sample_cash(Some("entry-0003")),
            "entry-0003",
        );
        assert!(plain.currency.is_none() && plain.exchange_rate.is_none());
    }

    #[test]
    fn a_swap_sends_its_key_both_sides_and_each_rate() {
        let mut p = sample_cash(None);
        p.terminal_id = 2;
        p.swap = Some(crate::queue::SwapPayload {
            swap_key: "swap-key-0001".into(),
            out_currency: "USD".into(),
            out_amount: 10.0,
            out_exchange_rate: None,
            in_currency: "KWD".into(),
            in_amount: 3.075,
            in_exchange_rate: Some("0.307".into()),
        });
        let swap = p.swap.clone().expect("swap");
        let req = super::currency_swap_request(&p, &swap);
        assert_eq!(req.swap_key, "swap-key-0001");
        assert_eq!(req.session_id.get(), 10);
        assert_eq!(req.terminal_id.map(|t| t.get()), Some(2));
        assert_eq!((req.out_currency.as_str(), req.out_amount), ("USD", 10.0));
        assert!(req.out_exchange_rate.is_none());
        assert_eq!((req.in_currency.as_str(), req.in_amount), ("KWD", 3.075));
        assert_eq!(req.in_exchange_rate.as_deref(), Some("0.307"));
    }

    #[test]
    fn a_close_sends_the_count_of_each_other_currency() {
        let counts = [crate::queue::CurrencyCount {
            currency: "LBP".into(),
            counted: 890000.0,
        }];
        let body = super::close_session_body(7, 79.5, &counts);
        assert_eq!(body["id"], "7");
        assert_eq!(body["closing_float"], 79.5);
        assert_eq!(body["counts"][0]["currency"], "LBP");
        assert_eq!(body["counts"][0]["counted"], 890000.0);
        let uncounted = super::close_session_body(7, 80.0, &[]);
        assert!(uncounted.get("counts").is_none());
    }

    #[test]
    fn a_sale_in_the_drawer_currency_is_paid_as_before() {
        let tender = OfflineTender {
            payment_method: "cash".into(),
            amount_paid: 21.6,
            local_order_id: "local-1".into(),
            ..Default::default()
        };
        assert_eq!(
            payment_body(55, &tender),
            serde_json::json!({ "order_id": "55", "payment_method": "cash", "amount_paid": 21.6 })
        );
    }

    #[test]
    fn a_sale_in_another_currency_sends_its_lines_and_the_tills_rate() {
        let tender = OfflineTender {
            payment_method: "cash".into(),
            amount_paid: 900000.0,
            local_order_id: "local-2".into(),
            cash_tendered: vec![CashLine {
                currency: "USD".into(),
                amount: 20.0,
                exchange_rate: None,
            }],
            change_given: vec![CashLine {
                currency: "KWD".into(),
                amount: 3.075,
                exchange_rate: Some("0.3075".into()),
            }],
            order_exchange_rate: Some("90000".into()),
        };
        assert_eq!(
            payment_body(56, &tender),
            serde_json::json!({
                "order_id": "56",
                "payment_method": "cash",
                "amount_paid": 900000.0,
                "cash_tendered": [{ "currency": "USD", "amount": 20.0 }],
                "change_given": [{ "currency": "KWD", "amount": 3.075, "exchange_rate": "0.3075" }],
                "order_exchange_rate": "90000"
            })
        );
    }
}
