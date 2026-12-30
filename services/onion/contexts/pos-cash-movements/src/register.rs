mod api;
mod application;
mod delivery;
mod domain;
mod goods;
mod history;
mod infrastructure;
mod posting;
pub mod review;
mod swap;
mod void;
use axum::{
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Extension, Router,
};
use domain::Failure;
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{contract_body, json_response, ContractChecks},
    tenant::TenantResolver,
};
use onion_pos_orders::application::{
    resume::{Change, Gate},
    Orders,
};
use onion_pos_sessions::domain::CurrencyAmount;
use onion_pos_store_credit::infrastructure::Ledger;
use std::sync::Arc;
use voxie_contracts::contracts::pos::cash::v1::types::{
    CashMovement, CreateRegisterEntryRequest as Input, CreateRegisterEntryResponse,
    LinkLegacyCashMovementRequest, LinkLegacyCashMovementResponse,
};

#[async_trait::async_trait]
pub trait SafeLocations: Send + Sync {
    async fn location_belongs_to_business(
        &self,
        business: i64,
        location: i64,
    ) -> Result<bool, String>;
}

/// Told once a customer's payment is on their invoices. The till does not wait for it.
pub trait PaymentNotices: Send + Sync {
    fn paid(&self, entry: &CashMovement);
}

pub struct Register {
    pub payments: Arc<dyn PaymentNotices>,
    pub safe_locations: Arc<dyn SafeLocations>,
    pub files: onion_cdn::file_links::FileLinks,
    pub tenant: Arc<dyn TenantResolver>,
    pub orders: Orders,
    pub gate: Arc<Gate>,
    pub ledger: Ledger,
}
pub fn router(service: Register) -> Router {
    Router::new()
        .route("/pos/cash/v1/swaps", post(swap::create))
        .route("/pos/cash/v1/safe-balances", axum::routing::get(api::safe))
        .route("/pos/cash/v1/movements", axum::routing::get(api::movements))
        .route("/pos/cash/v1/legacy-links", post(api::link_legacy))
        .route("/pos/cash/v1/legacy-links/review", post(api::review_legacy))
        .route(
            "/pos/cash/v1/legacy-links/confirm",
            post(api::confirm_legacy),
        )
        .route("/pos/cash/v1/drop", post(api::drop_cash))
        .route("/pos/cash/v1/pickup", post(api::pickup))
        .route("/pos/cash/v1/adjust", post(api::adjust))
        .route("/pos/cash/v1/entries", post(create))
        .route("/pos/cash/v1/entries/receipt", post(receipt::attach))
        .route("/pos/cash/v1/entries/void", post(void::create))
        .with_state(Arc::new(service))
}
fn validate(r: &Input) -> Result<(), Response> {
    let mut checks = ContractChecks::default();
    if r.client_entry_id.is_none() {
        checks.required("client_entry_id", "")
    }
    checks.length("client_entry_id", r.client_entry_id.as_deref(), 8, 64);
    if r.r#type.is_none() {
        checks.required("type", "")
    }
    if r.customer_id.is_some() {
        checks.required_positive("customer_id", r.customer_id)
    }
    checks.required_positive("branch_id", r.branch_id);
    checks.required_positive("session_id", r.session_id);
    checks.required_positive_amount("amount", r.amount);
    for (k, v, max) in [
        ("currency", &r.currency, 10),
        ("exchange_rate", &r.exchange_rate, 32),
        ("payment_method", &r.payment_method, 16),
        ("source", &r.source, 16),
        ("reference_number", &r.reference_number, 100),
        ("receipt_name", &r.receipt_name, 255),
        ("supplier_name", &r.supplier_name, 255),
        ("due_date", &r.due_date, 10),
        ("attachment_url", &r.attachment_url, 1024),
        ("description", &r.description, 2000),
        ("reason", &r.reason, 2000),
        ("note", &r.note, 1000),
        ("operator_token", &r.operator_token, 4096),
    ] {
        checks.length(k, v.as_deref(), 0, max)
    }
    checks.finish()
}
fn failure(e: Failure) -> Response {
    match e {
        Failure::Missing(m) => ApiError::not_found(m),
        Failure::Invalid => ApiError::bad_request("Invalid register entry"),
        Failure::Currency => ApiError::bad_request("Currency not accepted at this location"),
        Failure::Precision => {
            ApiError::bad_request("Amount has more decimals than its currency takes")
        }
        Failure::Expense => ApiError::new(
            StatusCode::CONFLICT,
            "Expenses and deliveries on account are not available at this till",
        ),
        Failure::OwnDrawer => {
            return json_response(
                StatusCode::FORBIDDEN,
                &serde_json::json!({
                    "code": "register_drawer_own",
                    "message": "Someone else has to adjust a drawer you run",
                }),
            )
        }
        Failure::Storage | Failure::Duplicate => {
            ApiError::internal("Failed to record register entry")
        }
    }
    .into_response()
}
async fn create(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let r: Input = contract_body(request).await?;
    validate(&r)?;
    let bad = |msg: &str| ApiError::bad_request(msg).into_response();
    let kind = domain::text(&r.r#type);
    if !matches!(
        kind,
        "cash_in"
            | "cash_out"
            | "expense"
            | "customer_payment"
            | "customer_deposit"
            | "drop"
            | delivery::KIND
    ) {
        return Err(bad("Unknown register entry type"));
    }
    let business = s
        .tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())?;
    let amount = CurrencyAmount::from_float64(r.amount.unwrap_or_default())
        .map_err(|_| bad("Amount must have at most three decimal places"))?;
    let occurred = domain::occurred(domain::text(&r.occurred_at)).map_err(bad)?;
    let change = Change {
        business,
        user: &u,
        id: 0,
        edit: (),
        gate: &s.gate,
        token: domain::text(&r.operator_token),
    };
    let actor = onion_pos_orders::api::register_actor(
        &s.orders,
        change,
        r.branch_id.unwrap_or_default(),
        occurred,
    )
    .await?;
    let photo = domain::text(&r.attachment_url);
    let photo = if photo.is_empty() {
        None
    } else {
        Some(s.check_photo(business, photo).await?)
    };
    let employee = actor.employee;
    let roster = actor.roster;
    let due = domain::due_date(&r);
    let mut draft =
        domain::draft(r, business, u.user_id, actor, amount, occurred).map_err(failure)?;
    draft.attachment_url = photo.clone();
    let (mut entry, duplicate) = infrastructure::record(&s.ledger.0, draft, amount, occurred, due)
        .await
        .map_err(failure)?;
    if !duplicate {
        if entry.r#type == "expense" {
            let filed = match s.ledger.0.acquire().await {
                Ok(mut conn) => posting::expense(&mut conn, &entry).await,
                Err(error) => Err(error),
            };
            if filed.is_err() {
                eprintln!("register expense deferred to Finance outbox");
            }
        }
        let mut stale = vec![format!("cache:pos_cash_movements:{business}:*")];
        if entry.supplier_id.is_some() {
            stale.push(
                onion_erp_suppliers::application::SupplierService::cache_scope_pattern(business),
            );
        }
        if !entry.items.is_empty() || entry.purchase_order_id.is_some() {
            stale.push(format!("purchase_orders:{business}:*"));
            stale.push(format!("cache:product:{business}:*"));
        }
        s.orders.backplane.invalidate(&stale).await;
    }
    let applied = if domain::customer(&entry.r#type) {
        let ok = s
            .ledger
            .apply_register_entry(business, entry.id)
            .await
            .is_ok();
        if entry.r#type == "customer_payment" {
            s.orders
                .backplane
                .invalidate(&[format!("cache:finance_invoices:{business}:*")])
                .await;
            // Also after a failure: the invoices are paid before the rest becomes credit.
            s.payments.paid(&entry);
        }
        ok
    } else {
        true
    };
    history::record(&s.ledger.0, &entry)
        .await
        .map_err(|_| ApiError::internal("Failed to record the entry in History").into_response())?;
    if !applied {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "The entry is recorded but not yet applied to the customer; send it again",
        )
        .into_response());
    }
    if duplicate {
        goods::load(&s.ledger.0, &mut entry)
            .await
            .map_err(|_| ApiError::internal("Failed to read the entry's goods").into_response())?;
        if let Some(link) = photo {
            s.attach(&mut entry, link, employee, roster, u.user_id, true)
                .await?;
        }
    }
    s.sign(&mut entry).await;
    Ok(json_response(
        StatusCode::OK,
        &CreateRegisterEntryResponse {
            entry: Some(Box::new(entry)),
            duplicate,
        },
    ))
}
mod receipt;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod movement_reads;
