use crate::{application::Customers, customer::*, dashboard::TopCustomer};
use axum::{
    extract::{Path, RawQuery, State},
    http::StatusCode,
    response::Response,
    routing::get,
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::{APP_CRM, APP_FINANCE},
    http::{
        first_query_value, json_response, onekit_error_response, parse_query_i32, parse_query_i64,
        ContractChecks,
    },
};
use std::sync::Arc;
pub fn router(s: Arc<Customers>) -> Router {
    Router::new()
        .route("/crm/loyalty/members", get(rewards::members))
        .route("/crm/loyalty/rewards", get(rewards::list))
        .route(
            "/crm/loyalty/rewards/upsert",
            axum::routing::post(rewards::save),
        )
        .route(
            "/crm/loyalty/v1/tiers",
            get(tiers::list::<false>).post(tiers::create),
        )
        .route(
            "/crm/loyalty/v1/tiers/{id}",
            axum::routing::put(tiers::update),
        )
        .route(
            "/crm/loyalty/tiers",
            get(tiers::list::<true>)
                .post(tiers::legacy::<false>)
                .put(tiers::legacy::<true>),
        )
        .route(
            "/crm/loyalty/tiers/{id}",
            axum::routing::delete(tiers::remove),
        )
        .route(
            "/crm/customer/v1/customers",
            get(list::<false>).post(create::<false>),
        )
        .route(
            "/crm/customer/v1/customers/{id}",
            get(detail).delete(delete).put(update),
        )
        .route("/crm/dashboard/v1/dashboard", get(dashboard::<false>))
        .route(
            "/crm/customers",
            get(list::<true>)
                .delete(legacy_delete)
                .post(create::<true>)
                .put(legacy_update),
        )
        .route("/crm/customers/detail", get(legacy_detail))
        .route("/crm/customers/record-visit", axum::routing::post(visit))
        .route(
            "/crm/loyalty/v1/config",
            get(config).patch(update_config::<false>),
        )
        .route(
            "/crm/loyalty/config",
            get(config).put(update_config::<true>),
        )
        .route(
            "/crm/loyalty/v1/award",
            axum::routing::post(points::<false, false>),
        )
        .route(
            "/crm/loyalty/v1/redeem",
            axum::routing::post(points::<false, true>),
        )
        .route(
            "/crm/loyalty/award",
            axum::routing::post(points::<true, false>),
        )
        .route(
            "/crm/loyalty/redeem",
            axum::routing::post(points::<true, true>),
        )
        .route("/crm/customers/import", axum::routing::post(import))
        .route("/crm/customers/merge", axum::routing::post(merge))
        .route("/crm/customers/detail/full", get(history::<false>))
        .route("/crm/customers/export", get(history::<true>))
        .route("/crm/loyalty/v1/transactions", get(transactions::<false>))
        .route("/crm/loyalty/transactions", get(transactions::<true>))
        .route("/crm/customers/timeline", get(timeline))
        .route("/crm/dashboard", get(dashboard::<true>))
        .with_state(s)
}
mod rewards;
mod tiers;
async fn update_config<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    use crate::loyalty::{UpdateLoyaltyConfigRequest, UpdateLoyaltyConfigResponse};
    let f: UpdateLoyaltyConfigRequest = if LEGACY {
        let mut raw: serde_json::Value = contract_body(request).await?;
        if let Some(obj) = raw.as_object_mut() {
            for key in [
                "bronze_min",
                "silver_min",
                "gold_min",
                "platinum_min",
                "points_expiry_days",
            ] {
                if let Some(v) = obj.get_mut(key).filter(|v| !v.is_null()) {
                    *v = serde_json::Value::String(
                        v.as_i64()
                            .ok_or_else(|| bad("invalid request body"))?
                            .to_string(),
                    );
                }
            }
        }
        serde_json::from_value(raw).map_err(|_| bad("invalid request body"))?
    } else {
        contract_body(request).await?
    };
    let thresholds = [
        ("bronze_min", f.bronze_min),
        ("silver_min", f.silver_min),
        ("gold_min", f.gold_min),
        ("platinum_min", f.platinum_min),
    ];
    let discounts = [
        ("bronze_discount_pct", f.bronze_discount_pct),
        ("silver_discount_pct", f.silver_discount_pct),
        ("gold_discount_pct", f.gold_discount_pct),
        ("platinum_discount_pct", f.platinum_discount_pct),
    ];
    if LEGACY {
        if f.points_per_currency_unit.unwrap_or_default() < 0. {
            return Err(bad("Points per currency unit must not be negative"));
        }
        if f.currency_per_point.unwrap_or_default() < 0. {
            return Err(bad("Currency per point must not be negative"));
        }
        if discounts.iter().any(|(_, v)| v.unwrap_or_default() < 0.) {
            return Err(bad("Discount percentages must not be negative"));
        }
    } else {
        let mut checks = ContractChecks::default();
        checks.required_positive_amount("points_per_currency_unit", f.points_per_currency_unit);
        checks.required_positive_amount("currency_per_point", f.currency_per_point);
        for (k, v) in thresholds {
            checks.required_positive(k, v)
        }
        for (k, v) in discounts {
            checks.required_positive_amount(k, v)
        }
        checks.required_positive("points_expiry_days", f.points_expiry_days);
        checks.finish()?;
    }
    for (k, v) in thresholds
        .into_iter()
        .chain([("points_expiry_days", f.points_expiry_days)])
    {
        if !(0..=i64::from(i32::MAX)).contains(&v.unwrap_or_default()) {
            return Err(bad(&format!("{k} must be between 0 and 2147483647")));
        }
    }
    if !thresholds.map(|(_, v)| v.unwrap_or_default()).is_sorted() {
        return Err(bad("loyalty tier thresholds must be in ascending order"));
    }
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    s.repo
        .set_config(b, u.user_id, f)
        .await
        .map_err(|_| failed("Failed to update loyalty config"))?;
    s.backplane
        .invalidate(&[format!("crm:loyalty_config:{b}|domain=v2")])
        .await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateLoyaltyConfigResponse {
            message: "Loyalty config updated successfully".into(),
        },
    ))
}
async fn config(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    let config = s
        .repo
        .config(b)
        .await
        .map_err(|_| failed("Failed to get loyalty config"))?;
    Ok(json_response(
        StatusCode::OK,
        &crate::loyalty::GetLoyaltyConfigResponse {
            config: Some(Box::new(config)),
        },
    ))
}
async fn visit(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Visit {
        customer_id: i64,
        amount: f64,
        award_points: bool,
    }
    let f: Visit = contract_body(request).await?;
    if f.customer_id == 0 {
        return Err(bad("Customer ID is required"));
    }
    if f.amount < 0. {
        return Err(bad("Amount must not be negative"));
    }
    let b = caller(
        &s,
        &u,
        if f.award_points {
            "crm:customers:edit"
        } else {
            "crm:customers:create"
        },
        false,
    )
    .await?;
    let failure = |_| failed("Failed to record visit");
    if s.repo
        .get(b, f.customer_id)
        .await
        .map_err(failure)?
        .is_none()
    {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Customer not found",
        ));
    }
    s.visit(b, u.user_id, f.customer_id, f.amount, f.award_points)
        .await
        .map_err(failure)?;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"message":"Visit recorded successfully"}),
    ))
}
async fn points<const LEGACY: bool, const REDEEM: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    use crate::{
        domain::{Points, PointsError},
        loyalty::*,
    };
    let input: Points = if LEGACY {
        contract_body(request).await?
    } else {
        let f: AwardPointsRequest = contract_body(request).await?;
        let mut checks = ContractChecks::default();
        checks.required_positive("customer_id", f.customer_id);
        checks.required_positive("points", f.points);
        checks.required("description", &f.description);
        checks.required("reference_type", &f.reference_type);
        checks.finish()?;
        Points {
            customer_id: f.customer_id.unwrap_or_default(),
            points: f.points.unwrap_or_default(),
            description: f.description,
            reference_id: f.reference_id,
            reference_type: f.reference_type,
        }
    };
    if input.customer_id == 0 {
        return Err(bad("Customer ID is required"));
    }
    if input.points <= 0 {
        return Err(bad("Points must be greater than zero"));
    }
    if input.points > i64::from(i32::MAX) {
        return Err(bad("Points exceed the maximum allowed value"));
    }
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    s.points(b, u.user_id, &input, REDEEM)
        .await
        .map_err(|e| match e {
            PointsError::Missing => {
                onekit_error_response(StatusCode::NOT_FOUND, "Customer not found")
            }
            PointsError::Capacity => {
                onekit_error_response(StatusCode::CONFLICT, "Loyalty balance capacity exceeded")
            }
            PointsError::Insufficient => bad("Insufficient loyalty points"),
            PointsError::Storage => failed(if REDEEM {
                "Failed to redeem points"
            } else {
                "Failed to award points"
            }),
        })?;
    if REDEEM {
        return Ok(json_response(
            StatusCode::OK,
            &RedeemPointsResponse {
                message: "Points redeemed successfully".into(),
            },
        ));
    }
    Ok(json_response(
        StatusCode::OK,
        &AwardPointsResponse {
            message: "Points awarded successfully".into(),
        },
    ))
}
async fn merge(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Merge {
        primary_id: i64,
        secondary_id: i64,
    }
    let Merge {
        primary_id,
        secondary_id,
    } = contract_body(request).await?;
    if primary_id == 0 {
        return Err(bad("Primary customer ID is required"));
    }
    if secondary_id == 0 {
        return Err(bad("Secondary customer ID is required"));
    }
    if primary_id == secondary_id {
        return Err(bad("Cannot merge a customer with itself"));
    }
    let b = caller(&s, &u, "crm:customers:delete", false).await?;
    s.repo
        .merge(b, u.user_id, primary_id, secondary_id)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Customer not found")
            }
            _ => failed("Failed to merge customers"),
        })?;
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &serde_json::json!({"message":"Customers merged successfully"}),
    ))
}
use crate::{domain::Entry, loyalty::LoyaltyTransaction};
async fn history<const EXPORT: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let mut id = parse_query_i32(q, "id")?;
    if EXPORT {
        id = parse_query_i32(q, "customer_id")?;
    }
    if id == 0 {
        return Err(bad("Customer ID is required"));
    }
    let id = i64::from(id);
    let b = caller(
        &s,
        &u,
        if EXPORT {
            "crm:customers:export"
        } else {
            "crm:customers:view"
        },
        false,
    )
    .await?;
    let failure = |_| {
        failed(if EXPORT {
            "Failed to export customer data"
        } else {
            "Failed to get customer detail"
        })
    };
    let customer = s
        .repo
        .get(b, id)
        .await
        .map_err(failure)?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Customer not found"))?;
    let (transactions, timeline) = s.history(b, id, EXPORT).await.map_err(failure)?;
    if EXPORT {
        #[derive(serde::Serialize)]
        struct Export {
            customer: Customer,
            transactions: Vec<LoyaltyTransaction>,
            timeline: Vec<Entry>,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Export {
                customer,
                transactions,
                timeline,
            },
        ));
    }
    #[derive(serde::Serialize)]
    struct Detail {
        customer: Customer,
        loyalty_transactions: Vec<LoyaltyTransaction>,
        recent_visits: Vec<Entry>,
    }
    Ok(json_response(
        StatusCode::OK,
        &Detail {
            customer,
            loyalty_transactions: transactions,
            recent_visits: timeline,
        },
    ))
}
async fn transactions<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let id = if LEGACY {
        let id = parse_query_i32(q, "customer_id")?;
        parse_query_i32(q, "limit")?;
        parse_query_i32(q, "offset")?;
        i64::from(id)
    } else {
        parse_query_i64(q, "customer_id")?
    };
    let page = parse_query_i64(q, "page")?.max(1);
    let size = parse_query_i64(q, "page_size")?;
    let page_size = if size < 1 { 20 } else { size.min(100) };
    let b = caller(&s, &u, "crm:loyalty:manage", false).await?;
    if page - 1 > i64::from(i32::MAX) / page_size {
        return Err(bad("page offset is too large"));
    }
    let result = s
        .repo
        .transactions(b, id, page, page_size)
        .await
        .map_err(|_| failed("Failed to list loyalty transactions"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Page {
            transactions: Vec<LoyaltyTransaction>,
            total: i64,
            page: i64,
            page_size: i64,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Page {
                transactions: result.transactions,
                total: result.total,
                page,
                page_size,
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &result))
}
async fn timeline(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    parse_query_i32(q, "id")?;
    let id = parse_query_i32(q, "customer_id")?;
    let limit = parse_query_i32(q, "limit")?;
    if id == 0 {
        return Err(bad("Customer ID is required"));
    }
    let b = caller(&s, &u, "crm:customers:view", false).await?;
    let cursor = first_query_value(q, "cursor")
        .filter(|v| !v.is_empty())
        .map(|v| crate::domain::cursor(&v).ok_or_else(|| bad("Invalid timeline cursor")))
        .transpose()?;
    let page = s
        .repo
        .timeline(
            b,
            i64::from(id),
            cursor,
            if (1..=100).contains(&limit) {
                limit
            } else {
                100
            },
        )
        .await
        .map_err(|_| failed("Failed to get customer timeline"))?;
    Ok(json_response(StatusCode::OK, &page))
}
use crate::domain::{valid_date, Edit};
use axum::extract::Request;
use onion_platform::http::contract_body;
fn bad(msg: &str) -> Response {
    onekit_error_response(StatusCode::BAD_REQUEST, msg)
}
fn check_date(raw: &str) -> Result<(), Response> {
    if valid_date(raw) {
        Ok(())
    } else {
        Err(bad("Invalid date of birth format, expected YYYY-MM-DD"))
    }
}
async fn fields<T: serde::de::DeserializeOwned>(
    request: Request,
) -> Result<(Option<T>, bool, bool), Response> {
    decode_fields(contract_body(request).await?)
}
fn decode_fields<T: serde::de::DeserializeOwned>(
    mut raw: serde_json::Value,
) -> Result<(Option<T>, bool, bool), Response> {
    let tags = raw["tags"].is_array();
    let consent = raw["consent"].is_object();
    if let Some(obj) = raw.as_object_mut() {
        obj.retain(|_, v| !v.is_null());
    }
    Ok((
        serde_json::from_value(raw).map_err(|_| bad("invalid request body"))?,
        tags,
        consent,
    ))
}
async fn import(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    #[derive(Default, serde::Deserialize)]
    #[serde(default)]
    struct Batch {
        customers: Option<Vec<serde_json::Value>>,
        dedupe: bool,
    }
    #[derive(serde::Serialize)]
    struct ResultCounts {
        total_processed: usize,
        imported: usize,
        failed: usize,
        message: &'static str,
    }
    let batch: Batch = contract_body(request).await?;
    let rows = batch.customers.unwrap_or_default();
    let total_processed = rows.len();
    if rows.is_empty() {
        return Err(bad("At least one customer is required"));
    }
    if rows.len() > 1000 {
        return Err(bad("Too many customers per import batch"));
    }
    let mut items = Vec::new();
    for mut raw in rows {
        if let Some(obj) = raw.as_object_mut() {
            obj.remove("consent");
        }
        let (item, tags, _) = decode_fields::<CreateCustomerRequest>(raw)?;
        if let Some(f) = item.filter(|f| !f.first_name.is_empty() && valid_date(&f.date_of_birth)) {
            items.push((f, tags));
        }
    }
    let b = caller(&s, &u, "crm:customers:create", false).await?;
    let invalid = total_processed - items.len();
    let (imported, failed) = s.import(b, u.user_id, items, batch.dedupe).await;
    Ok(json_response(
        StatusCode::OK,
        &ResultCounts {
            total_processed,
            imported,
            failed: failed + invalid,
            message: "Import completed",
        },
    ))
}
async fn create<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let (body, tags, consent) = fields::<CreateCustomerRequest>(request).await?;
    let input = body.unwrap_or_default();
    if LEGACY && input.first_name.is_empty() {
        return Err(bad("First name is required"));
    }
    let mut checks = ContractChecks::default();
    checks.required("first_name", &input.first_name);
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:create", false).await?;
    check_date(&input.date_of_birth)?;
    let customer_id = s
        .repo
        .create(b, u.user_id, input, tags, consent)
        .await
        .map_err(|_| failed("Failed to create customer"))?;
    s.invalidate(b).await;
    let message = "Customer created successfully".to_owned();
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Created {
            customer_id: i64,
            message: String,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Created {
                customer_id,
                message,
            },
        ));
    }
    Ok(json_response(
        StatusCode::OK,
        &CreateCustomerResponse {
            customer_id,
            message,
        },
    ))
}
async fn legacy_update(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let edit: Edit = contract_body(request).await?;
    if edit.id == 0 {
        return Err(bad("Customer ID is required"));
    }
    if edit.first_name.is_empty() {
        return Err(bad("First name is required"));
    }
    let b = caller(&s, &u, "crm:customers:edit", false).await?;
    save(&s, b, edit).await
}
async fn update(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let (body, tags, consent) = fields::<UpdateCustomerBody>(request).await?;
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", &raw)?;
    if let Some(f) = &body {
        checks.required("body: first_name", &f.first_name)
    }
    checks.finish()?;
    let b = caller(&s, &u, "crm:customers:edit", false).await?;
    let f = body.ok_or_else(|| bad("Customer details are required"))?;
    save(
        &s,
        b,
        Edit {
            id,
            first_name: f.first_name,
            last_name: Some(f.last_name),
            email: Some(f.email),
            phone: Some(f.phone),
            date_of_birth: Some(f.date_of_birth),
            gender: Some(f.gender),
            address: Some(f.address),
            city: Some(f.city),
            country: Some(f.country),
            notes: Some(f.notes),
            tags: tags.then_some(f.tags),
            consent: consent.then_some(f.consent),
            is_active: f.is_active,
            loyalty_tier: None,
        },
    )
    .await
}
async fn save(s: &Customers, b: i64, edit: Edit) -> Result<Response, Response> {
    let failure = |_| failed("Failed to update customer");
    let missing = || onekit_error_response(StatusCode::NOT_FOUND, "Customer not found");
    let mut current = s
        .repo
        .get(b, edit.id)
        .await
        .map_err(failure)?
        .ok_or_else(missing)?;
    check_date(edit.date_of_birth.as_deref().unwrap_or_default())?;
    edit.apply(&mut current);
    if !s.repo.update(b, current).await.map_err(failure)? {
        return Err(missing());
    }
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &UpdateCustomerResponse {
            message: "Customer updated successfully".into(),
        },
    ))
}
async fn delete(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    remove(&s, &u, path(&raw)?).await
}
async fn legacy_delete(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let id = parse_query_i32(q.as_deref(), "id")?;
    if id == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Customer ID is required",
        ));
    }
    remove(&s, &u, i64::from(id)).await
}
async fn remove(s: &Customers, u: &AuthUser, id: i64) -> Result<Response, Response> {
    let b = caller(s, u, "crm:customers:delete", false).await?;
    if !s
        .repo
        .delete(b, id)
        .await
        .map_err(|_| failed("Failed to delete customer"))?
    {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Customer not found",
        ));
    }
    s.invalidate(b).await;
    Ok(json_response(
        StatusCode::OK,
        &DeleteCustomerResponse {
            message: "Customer deleted successfully".into(),
        },
    ))
}
async fn caller(
    s: &Customers,
    u: &AuthUser,
    permission: &str,
    list: bool,
) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_CRM, permission)
        && !(list
            && u.has_app_access(APP_FINANCE)
            && ["finance:invoices:view", "finance:invoices:create"]
                .iter()
                .any(|p| u.has_app_permission(APP_FINANCE, p)))
    {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn failed(message: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, message)
}
async fn list<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(raw): RawQuery,
) -> Result<Response, Response> {
    let q = raw.as_deref();
    let text = |key: &str| first_query_value(q, key).unwrap_or_default();
    let number = |key: &str| {
        if LEGACY {
            parse_query_i32(q, key).map(i64::from)
        } else {
            parse_query_i64(q, key)
        }
    };
    let f = ListCustomersRequest {
        search: text("search"),
        tier: text("tier"),
        tag: text("tag"),
        page: number("page")?,
        page_size: number("page_size")?,
    };
    if LEGACY {
        number("limit")?;
        number("offset")?;
    }
    let b = caller(&s, &u, "crm:customers:view", !LEGACY).await?;
    let page = s
        .repo
        .list(b, f)
        .await
        .map_err(|_| failed("Failed to list customers"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Page {
            customers: Vec<Customer>,
            total: i64,
            page: i64,
            page_size: i64,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Page {
                customers: page.customers,
                total: page.total,
                page: page.page,
                page_size: page.page_size,
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &page))
}
fn path(raw: &str) -> Result<i64, Response> {
    let mut checks = ContractChecks::default();
    let id = checks.positive_path_id("id", raw)?;
    checks.finish()?;
    Ok(id)
}
async fn detail(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    read(&s, &u, path(&raw)?).await
}
async fn legacy_detail(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    read(&s, &u, i64::from(parse_query_i32(q.as_deref(), "id")?)).await
}
async fn read(s: &Customers, u: &AuthUser, id: i64) -> Result<Response, Response> {
    let b = caller(s, u, "crm:customers:view", false).await?;
    if id == 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Customer ID is required",
        ));
    }
    let customer = s
        .repo
        .get(b, id)
        .await
        .map_err(|_| failed("Failed to get customer"))?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Customer not found"))?;
    Ok(json_response(
        StatusCode::OK,
        &GetCustomerResponse {
            customer: Some(Box::new(customer)),
        },
    ))
}
async fn dashboard<const LEGACY: bool>(
    State(s): State<Arc<Customers>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = caller(&s, &u, "crm:customers:view", false).await?;
    let result = s
        .repo
        .dashboard(b)
        .await
        .map_err(|_| failed("Failed to get dashboard stats"))?;
    if LEGACY {
        #[derive(serde::Serialize)]
        struct Dashboard {
            total_customers: i64,
            new_this_month: i64,
            active_loyalty_members: i64,
            top_customers: Vec<TopCustomer>,
        }
        return Ok(json_response(
            StatusCode::OK,
            &Dashboard {
                total_customers: result.total_customers,
                new_this_month: result.new_this_month,
                active_loyalty_members: result.active_loyalty_members,
                top_customers: result.top_customers,
            },
        ));
    }
    Ok(json_response(StatusCode::OK, &result))
}
