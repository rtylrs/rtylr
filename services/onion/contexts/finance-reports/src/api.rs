use crate::{application::Reports, domain::Range, report::*, tax};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, post},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    authorization::APP_FINANCE,
    http::{
        contract_body, first_query_value, json_response, onekit_error_response, ContractChecks,
    },
};
use std::sync::Arc;
const TAX: &str = "finance:tax:configure";
pub fn router(s: Arc<Reports>) -> Router {
    Router::new()
        .route("/finance/dashboard/v1/dashboard", get(dashboard))
        .route("/finance/statement/v1/balance-sheet", get(sheet))
        .route("/finance/statement/v1/cash-flow", get(flow::<false>))
        .route("/finance/statement/v1/cash-flow/daily", get(flow::<true>))
        .route("/finance/report/v1/pl", get(period::<false>))
        .route("/finance/report/v1/tax", get(period::<true>))
        .route(
            "/finance/report/v1/expense-categories",
            get(categories).post(create_category),
        )
        .route(
            "/finance/report/v1/tax-config",
            get(configs).post(create_tax),
        )
        .route(
            "/finance/report/v1/tax-config/{id}/default",
            post(set_default_tax),
        )
        .route("/finance/tax/v1/tax", get(default_tax).put(replace))
        .route("/finance/tax/v1/pl", get(lifetime))
        .with_state(s)
}
async fn business(s: &Reports, u: &AuthUser, p: &str) -> Result<i64, Response> {
    let denied = || {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    };
    if !u.has_app_permission(APP_FINANCE, p) {
        return Err(denied());
    }
    s.tenant
        .resolve_business_id(u.business_id, u.user_id)
        .await
        .map_err(|_| denied())
}
fn failed(msg: &str) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, msg)
}
async fn dashboard(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, "finance:reports:view").await?;
    let result = s
        .store
        .dashboard(b, onion_platform::invoices::today(b))
        .await
        .map_err(|_| failed("Failed to get finance dashboard"))?;
    Ok(json_response(StatusCode::OK, &result))
}
async fn sheet(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, "finance:reports:view").await?;
    let raw = first_query_value(q.as_deref(), "as_of").unwrap_or_default();
    let date = if raw.is_empty() {
        chrono::Utc::now().date_naive()
    } else {
        chrono::NaiveDate::parse_from_str(&raw, "%Y-%m-%d")
            .ok()
            .filter(|d| raw.len() == 10 && d.to_string() == raw)
            .ok_or_else(|| {
                onekit_error_response(
                    StatusCode::BAD_REQUEST,
                    "as_of must be a date in YYYY-MM-DD format",
                )
            })?
    };
    let sheet = s
        .sheet(b, date)
        .await
        .map_err(|_| failed("Failed to generate balance sheet"))?;
    Ok(json_response(StatusCode::OK, &sheet))
}
async fn flow<const DAILY: bool>(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let b = business(&s, &u, "finance:reports:view").await?;
    let raw = first_query_value(q.as_deref(), "period").unwrap_or_default();
    let range = Range::new(raw.trim().into(), "");
    if DAILY {
        if !matches!(range.period.as_str(), "month" | "quarter" | "year") {
            return Err(onekit_error_response(
                StatusCode::BAD_REQUEST,
                "period must be month, quarter or year",
            ));
        }
        let daily = s
            .store
            .daily(b, range)
            .await
            .map_err(|_| failed("Failed to load the cash flow"))?;
        Ok(json_response(StatusCode::OK, &daily))
    } else {
        let flow = s
            .store
            .flow(b, range)
            .await
            .map_err(|_| failed("Failed to generate cash flow report"))?;
        Ok(json_response(StatusCode::OK, &flow))
    }
}
async fn period<const IS_TAX: bool>(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    RawQuery(q): RawQuery,
) -> Result<Response, Response> {
    let date = first_query_value(q.as_deref(), "date").unwrap_or_default();
    let mut c = ContractChecks::default();
    c.required("date", &date);
    c.finish()?;
    let b = business(&s, &u, "finance:reports:view").await?;
    let r = Range::new(
        first_query_value(q.as_deref(), "period").unwrap_or_default(),
        &date,
    );
    if IS_TAX {
        let report = s
            .store
            .tax_report(b, r)
            .await
            .map_err(|_| failed("Failed to generate tax report"))?;
        Ok(json_response(StatusCode::OK, &report))
    } else {
        let report = s
            .store
            .pl(b, r)
            .await
            .map_err(|_| failed("Failed to generate P&L report"))?;
        Ok(json_response(StatusCode::OK, &report))
    }
}
async fn categories(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, "finance:expenses:view").await?;
    let categories = s
        .store
        .categories(b)
        .await
        .map_err(|_| failed("Failed to list expense categories"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListExpenseCategoryDetailsResponse { categories },
    ))
}
async fn create_category(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateExpenseCategoryDetailRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.required("color", &f.color);
    c.required("icon", &f.icon);
    c.finish()?;
    let b = business(&s, &u, "finance:expenses:create").await?;
    let category = s
        .create_category(b, f)
        .await
        .map_err(|_| failed("Failed to create expense category"))?;
    Ok(json_response(
        StatusCode::OK,
        &CreateExpenseCategoryDetailResponse {
            category: Some(Box::new(category)),
        },
    ))
}
async fn configs(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, TAX).await?;
    let configs = s
        .store
        .taxes(b)
        .await
        .map_err(|_| failed("Failed to list tax configs"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListTaxConfigResponse { configs },
    ))
}
/// The kinds the `finance_tax_config.type` column holds.
const TAX_TYPES: [&str; 4] = ["vat", "sales_tax", "gst", "other"];
async fn create_tax(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: CreateTaxConfigRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("name", &f.name);
    c.required_nonnegative("rate", Some(f.rate));
    c.required("type", &f.r#type);
    c.finish()?;
    // A rate above 100 is a typo, and overflows the decimal(5,2) column.
    if !f.rate.is_finite() || f.rate > 100.0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "rate must be between 0 and 100",
        ));
    }
    if !TAX_TYPES.contains(&f.r#type.as_str()) {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "type must be one of vat, sales_tax, gst or other",
        ));
    }
    let b = business(&s, &u, TAX).await?;
    let is_default = f.is_default;
    let config = s.store.create_tax(b, f).await.map_err(|e| match e {
        sqlx::Error::Database(db) if db.is_unique_violation() => onekit_error_response(
            StatusCode::CONFLICT,
            "A tax rate with this name already exists",
        ),
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Business not found")
        }
        _ => failed("Failed to create tax config"),
    })?;
    if is_default {
        s.backplane.invalidate(&[format!("cache:tax:{b}:*")]).await;
    }
    Ok(json_response(
        StatusCode::OK,
        &CreateTaxConfigResponse {
            config: Some(Box::new(config)),
        },
    ))
}
async fn set_default_tax(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Result<Response, Response> {
    let id = raw_id
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| {
            onekit_error_response(StatusCode::BAD_REQUEST, "id must be greater than 0")
        })?;
    let b = business(&s, &u, TAX).await?;
    let config = s
        .store
        .set_default_tax(b, id)
        .await
        .map_err(|e| match e {
            sqlx::Error::RowNotFound => {
                onekit_error_response(StatusCode::NOT_FOUND, "Business not found")
            }
            _ => failed("Failed to set the default tax rate"),
        })?
        .ok_or_else(|| onekit_error_response(StatusCode::NOT_FOUND, "Tax config not found"))?;
    s.backplane.invalidate(&[format!("cache:tax:{b}:*")]).await;
    Ok(json_response(
        StatusCode::OK,
        &SetDefaultTaxConfigResponse {
            config: Some(Box::new(config)),
        },
    ))
}
async fn default_tax(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, TAX).await?;
    let config = s.store.default_tax(b).await.map_err(|e| match e {
        sqlx::Error::RowNotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Tax config not found")
        }
        _ => failed("Failed to get tax config"),
    })?;
    Ok(json_response(
        StatusCode::OK,
        &tax::GetTaxConfigResponse {
            config: Some(Box::new(config)),
        },
    ))
}
async fn replace(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let f: tax::UpdateTaxConfigRequest = contract_body(req).await?;
    let mut c = ContractChecks::default();
    c.required("tax_name", &f.tax_name);
    c.required_nonnegative("tax_rate", Some(f.tax_rate));
    c.finish()?;
    let b = business(&s, &u, TAX).await?;
    s.store
        .replace(b, u.user_id, f)
        .await
        .map_err(|_| failed("Failed to update tax config"))?;
    s.backplane.invalidate(&[format!("cache:tax:{b}:*")]).await;
    Ok(json_response(
        StatusCode::OK,
        &tax::UpdateTaxConfigResponse {
            message: "Tax config updated successfully".into(),
        },
    ))
}
async fn lifetime(
    State(s): State<Arc<Reports>>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let b = business(&s, &u, TAX).await?;
    let report = s
        .store
        .lifetime(b)
        .await
        .map_err(|_| failed("Failed to get P&L report"))?;
    Ok(json_response(StatusCode::OK, &report))
}
#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod tax_default_tests;
