use crate::{application::Register, domain::Page};
mod discard;
mod menu;
mod stock;
#[cfg(test)]
mod discard_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod stock_actor_tests;
#[cfg(test)]
mod stock_use_tests;
#[cfg(test)]
mod waste_tests;
pub fn public_router(service: Arc<Register>) -> Router {
    Router::new()
        .route("/pos/menu-item/v1/menu-items/public", get(menu::public))
        .with_state(service)
}
use axum::{
    extract::{RawQuery, Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    errors::ApiError,
    http::{
        contract_body, first_query_value, json_response, parse_query_i32, parse_query_i64,
        ContractChecks,
    },
};
use onion_pos_orders::{
    api::{operator_header, register_access, register_actor},
    application::resume::Change,
    domain::register_page,
};
use std::sync::Arc;
use voxie_contracts::contracts::pos::supplier::v1::types::{
    CreateRegisterSupplierRequest, CreateRegisterSupplierResponse,
};

pub fn router(service: Arc<Register>) -> Router {
    Router::new()
        .route("/pos/menu-item/v1/catalog", get(menu::catalog))
        .route(
            "/pos/menu-item/v1/menu-items",
            get(menu::list).post(menu::create),
        )
        .route(
            "/pos/menu-item/v1/menu-items/{id}",
            axum::routing::put(menu::update),
        )
        .route("/pos/stock/v1/adjust", axum::routing::post(stock::adjust))
        .route("/pos/stock/v1/receive", axum::routing::post(stock::receive))
        .route("/pos/stock/v1/waste", axum::routing::post(stock::waste))
        .route(
            "/pos/stock/v1/discards",
            axum::routing::post(discard::record),
        )
        .route(
            "/pos/stock/v1/transfer",
            axum::routing::post(stock::transfer),
        )
        .route("/pos/stock/v1/inventory", get(stock::inventory))
        .route("/pos/stock/v1/low-stock", get(stock::low))
        .route("/pos/stock/v1/movements", get(stock::movements))
        .route("/pos/product/v1/products", get(products))
        .route(
            "/pos/customer/v1/customers",
            get(customers).post(create_customer),
        )
        .route("/pos/expense-category/v1/categories", get(categories))
        .route("/pos/bill/v1/open-bills", get(bills))
        .route("/pos/invoice/v1/open-invoices", get(invoices))
        .route(
            "/pos/supplier/v1/suppliers",
            get(suppliers).post(create_supplier),
        )
        .route("/pos/purchase-order/v1/open-orders", get(purchases))
        .with_state(service)
}
async fn products(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
    req: Request,
) -> Result<Response, Response> {
    let p = page(&s, &u, raw.as_deref(), req, None, 100).await?;
    let query = first_query_value(raw.as_deref(), "query").unwrap_or_default();
    let takes_stock = first_query_value(raw.as_deref(), "takes_stock").as_deref() == Some("true");
    let result = s
        .catalog
        .products(p, &query, takes_stock)
        .await
        .map_err(|_| ApiError::internal("Failed to list products").into_response())?;
    Ok(json_response(StatusCode::OK, &result))
}
use voxie_contracts::contracts::pos::customer::v1::types::{
    CreateCustomerRequest, CreateCustomerResponse, SearchCustomersResponse,
};
async fn customers(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let query = first_query_value(raw.as_deref(), "query").unwrap_or_default();
    let mut checks = ContractChecks::default();
    checks.required("query", &query);
    checks.finish()?;
    let b = business(&s, &u).await?;
    let customers = s
        .catalog
        .contacts(b, query.trim())
        .await
        .map_err(|_| ApiError::internal("Failed to search customers").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &SearchCustomersResponse { customers },
    ))
}
async fn create_customer(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let input: CreateCustomerRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("first_name", &input.first_name);
    checks.finish()?;
    let b = business(&s, &u).await?;
    let marketing_opt_in = input.marketing_opt_in == Some(true);
    let customer = crate::domain::contact(input)
        .map_err(|message| ApiError::bad_request(message).into_response())?;
    let saved = s
        .add_customer(b, u.user_id, customer, marketing_opt_in)
        .await
        .map_err(|_| ApiError::internal("Failed to create customer").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &CreateCustomerResponse {
            customer: Some(Box::new(saved)),
        },
    ))
}
async fn business(s: &Register, u: &AuthUser) -> Result<i64, Response> {
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| ApiError::permission_denied().into_response())
}
async fn page(
    s: &Register,
    u: &AuthUser,
    raw: Option<&str>,
    req: Request,
    party_key: Option<&str>,
    cap: i32,
) -> Result<Page, Response> {
    let location = parse_query_i64(raw, "location_id")?;
    let party = party_key
        .map(|k| parse_query_i64(raw, k))
        .transpose()?
        .unwrap_or_default();
    let (limit, offset) = register_page(
        parse_query_i32(raw, "page")?,
        parse_query_i32(raw, "page_size")?,
        cap,
    );
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", Some(location));
    if let Some(key) = party_key {
        checks.required_positive(key, Some(party))
    }
    checks.finish()?;
    let business = business(s, u).await?;
    register_access(&s.orders, &s.gate, u, business, location, req).await?;
    Ok(Page {
        business,
        location,
        party,
        limit,
        offset,
    })
}
macro_rules! picker {
    ($method:ident,$key:expr,$cap:literal,$message:literal) => {
        async fn $method(
            State(s): State<Arc<Register>>,
            Extension(u): Extension<AuthUser>,
            RawQuery(raw): RawQuery,
            req: Request,
        ) -> Result<Response, Response> {
            let p = page(&s, &u, raw.as_deref(), req, $key, $cap).await?;
            let result = s
                .catalog
                .$method(p)
                .await
                .map_err(|_| ApiError::internal($message).into_response())?;
            Ok(json_response(StatusCode::OK, &result))
        }
    };
}
picker!(categories, None, 200, "Failed to list expense categories");
picker!(bills, Some("supplier_id"), 100, "Failed to list open bills");
picker!(
    invoices,
    Some("customer_id"),
    100,
    "Failed to list open invoices"
);
picker!(
    purchases,
    Some("supplier_id"),
    20,
    "Failed to list open purchase orders"
);
async fn suppliers(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
    req: Request,
) -> Result<Response, Response> {
    let p = page(&s, &u, raw.as_deref(), req, None, 100).await?;
    let query = first_query_value(raw.as_deref(), "query").unwrap_or_default();
    let result = s
        .catalog
        .suppliers(p, &query)
        .await
        .map_err(|_| ApiError::internal("Failed to list suppliers").into_response())?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn create_supplier(
    State(s): State<Arc<Register>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let header = operator_header(&req);
    let input: CreateRegisterSupplierRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required_positive("location_id", Some(input.location_id));
    checks.required("name", &input.name);
    checks.finish()?;
    let b = business(&s, &u).await?;
    let token = input
        .operator_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&header);
    register_actor(
        &s.orders,
        Change {
            business: b,
            user: &u,
            id: 0,
            edit: (),
            token,
            gate: &s.gate,
        },
        input.location_id,
        None,
    )
    .await?;
    let name = input.name.trim();
    let phone = input.phone.as_deref().unwrap_or_default().trim();
    if name.is_empty() {
        return Err(ApiError::bad_request("Supplier name is required").into_response());
    }
    if name.chars().count() > 255 || phone.chars().count() > 50 {
        return Err(ApiError::bad_request("Supplier name or phone is too long").into_response());
    }
    let (supplier, created) = s
        .find_or_create(b, name, phone)
        .await
        .map_err(|_| ApiError::internal("Failed to add supplier").into_response())?;
    Ok(json_response(
        StatusCode::OK,
        &CreateRegisterSupplierResponse {
            supplier: Some(Box::new(supplier)),
            created,
        },
    ))
}
