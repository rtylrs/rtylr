use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, put};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, onekit_error_response, parse_query_i32,
    parse_query_i64, validation_error_response,
};

use voxie_contracts::contracts::hub::currency::v1::types as dto;

use crate::application::CurrencyService;
use crate::domain::{
    all_currencies, format_time, is_currency_code_format, is_rate_format, AcceptedCurrency,
    CurrencyError, ExchangeRate,
};

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";
const VIEW_PERMISSION: &str = "hub:business:settings:view";
const MANAGE_PERMISSION: &str = "hub:business:settings:manage";
/// Held for the whole business only: a rate applies to every location.
const RATE_OVERRIDE_PERMISSION: &str = "pos:rates:manage";
const POS_APP: &str = "pos";

pub fn router(service: Arc<CurrencyService>) -> Router {
    Router::new()
        .route(
            "/hub/currency/v1/currencies",
            get(list_currencies).post(add_currency),
        )
        .route(
            "/hub/currency/v1/supported-currencies",
            get(list_supported_currencies),
        )
        .route(
            "/hub/currency/v1/currencies/{code}",
            delete(remove_currency),
        )
        .route(
            "/hub/currency/v1/settings",
            get(get_currency_settings).put(set_currency_settings),
        )
        .route("/hub/currency/v1/rates", get(list_exchange_rates))
        .route("/hub/currency/v1/rates/{code}", put(set_exchange_rate))
        .route(
            "/hub/currency/v1/rates/{code}/override",
            delete(clear_exchange_rate),
        )
        .route(
            "/hub/currency/v1/rates/{code}/changes",
            get(list_exchange_rate_changes),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn optional_string(value: String) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn to_accepted_dto(currency: AcceptedCurrency) -> dto::AcceptedCurrency {
    dto::AcceptedCurrency {
        code: currency.code,
        minor_units: currency.minor_units,
        is_base: currency.is_base,
    }
}

fn rate_to_dto(rate: ExchangeRate) -> dto::ExchangeRate {
    let (in_use, source, at) = rate.in_use();
    let rate_value = in_use.to_string();
    let source_value = source.to_string();
    let auto_rate = rate.auto_rate;
    let rate_at = at.map(format_time);
    dto::ExchangeRate {
        code: rate.code,
        minor_units: rate.minor_units,
        rate: optional_string(rate_value),
        source: source_value,
        auto_rate: optional_string(auto_rate),
        rate_at,
    }
}

fn rate_error(error: CurrencyError, fallback: &str) -> Response {
    match error {
        CurrencyError::InvalidRate => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "The rate must be a number above zero",
        ),
        CurrencyError::BaseRate => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "The base currency's rate is always 1",
        ),
        CurrencyError::NotAccepted => onekit_error_response(
            StatusCode::NOT_FOUND,
            "The business does not accept this currency",
        ),
        CurrencyError::NoOverride => onekit_error_response(
            StatusCode::NOT_FOUND,
            "No override is set for this currency",
        ),
        _ => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, fallback),
    }
}

async fn caller_business(
    service: &CurrencyService,
    auth_user: &AuthUser,
    permission: Option<&str>,
    rate_override: bool,
) -> Result<i64, Response> {
    if auth_user.user_id <= 0 {
        return Err(permission_denied());
    }
    let allowed = if rate_override {
        auth_user.has_dashboard_permission(MANAGE_PERMISSION)
            || auth_user.has_business_wide_app_permission(POS_APP, RATE_OVERRIDE_PERMISSION)
    } else if let Some(permission) = permission {
        auth_user.has_dashboard_permission(permission)
    } else {
        true
    };
    if !allowed {
        return Err(permission_denied());
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|error| {
            eprintln!(
                "Failed to resolve currency business {}: {error}",
                auth_user.business_id
            );
            permission_denied()
        })
}

fn settings_response(business_id: i64, result: Result<String, CurrencyError>) -> Response {
    match result {
        Ok(register_rate_gap_percent) => json_response(
            StatusCode::OK,
            &dto::CurrencySettings {
                register_rate_gap_percent,
            },
        ),
        Err(error) => {
            eprintln!("Currency settings failed for business {business_id}: {error}");
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to access currency settings",
            )
        }
    }
}

async fn get_currency_settings(
    State(service): State<Arc<CurrencyService>>,
    Extension(user): Extension<AuthUser>,
) -> Response {
    let permission = if user.has_dashboard_permission(MANAGE_PERMISSION) {
        MANAGE_PERMISSION
    } else {
        VIEW_PERMISSION
    };
    let business_id = match caller_business(&service, &user, Some(permission), false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    settings_response(business_id, service.rate_gap_percent(business_id).await)
}

async fn set_currency_settings(
    State(service): State<Arc<CurrencyService>>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let business_id = match caller_business(&service, &user, Some(MANAGE_PERMISSION), false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req: dto::SetCurrencySettingsRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if let Err(error) = req.validate() {
        return validation_error_response(vec![error.to_string()]);
    }
    settings_response(
        business_id,
        service
            .set_rate_gap_percent(business_id, user.user_id, &req.register_rate_gap_percent)
            .await,
    )
}

async fn list_currencies(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match caller_business(&service, &auth_user, None, false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.list(business_id).await {
        Ok(currencies) => json_response(
            StatusCode::OK,
            &dto::ListCurrenciesResponse {
                currencies: currencies.into_iter().map(to_accepted_dto).collect(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list currencies",
        ),
    }
}

async fn list_supported_currencies(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    if let Err(response) = caller_business(&service, &auth_user, None, false).await {
        return response;
    }
    let currencies = all_currencies()
        .iter()
        .map(|currency| dto::SupportedCurrency {
            code: currency.code.clone(),
            minor_units: currency.minor_units,
        })
        .collect();
    json_response(
        StatusCode::OK,
        &dto::ListSupportedCurrenciesResponse { currencies },
    )
}

async fn add_currency(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let req: dto::AddCurrencyRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.code.is_empty() {
        violations.push("code is required".to_string());
    } else if !is_currency_code_format(&req.code) {
        violations.push("code has an invalid format".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user_id = auth_user.user_id;
    let business_id =
        match caller_business(&service, &auth_user, Some(MANAGE_PERMISSION), false).await {
            Ok(id) => id,
            Err(response) => return response,
        };
    match service.add(business_id, user_id, &req.code).await {
        Ok(currency) => json_response(
            StatusCode::OK,
            &dto::AddCurrencyResponse {
                currency: Some(Box::new(to_accepted_dto(currency))),
            },
        ),
        Err(CurrencyError::UnknownCurrency) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Unknown currency code")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to add the currency",
        ),
    }
}

async fn remove_currency(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(code): Path<String>,
) -> Response {
    if !code.is_empty() && !is_currency_code_format(&code) {
        return validation_error_response(vec!["code has an invalid format".to_string()]);
    }
    let user_id = auth_user.user_id;
    let business_id =
        match caller_business(&service, &auth_user, Some(MANAGE_PERMISSION), false).await {
            Ok(id) => id,
            Err(response) => return response,
        };
    match service.remove(business_id, user_id, &code).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &dto::RemoveCurrencyResponse {
                message: "Currency removed".to_string(),
            },
        ),
        Err(CurrencyError::BaseCurrency) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            "The base currency cannot be removed",
        ),
        Err(CurrencyError::NotAccepted) => onekit_error_response(
            StatusCode::NOT_FOUND,
            "The business does not accept this currency",
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to remove the currency",
        ),
    }
}

async fn list_exchange_rates(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let business_id = match caller_business(&service, &auth_user, None, false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.rates(business_id).await {
        Ok((base, rates)) => json_response(
            StatusCode::OK,
            &dto::ListExchangeRatesResponse {
                base_currency: base,
                rates: rates.into_iter().map(rate_to_dto).collect(),
            },
        ),
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list exchange rates",
        ),
    }
}

async fn set_exchange_rate(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(code): Path<String>,
    request: Request,
) -> Response {
    let mut req: dto::SetExchangeRateRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.code = code;
    let mut violations = Vec::new();
    if !req.code.is_empty() && !is_currency_code_format(&req.code) {
        violations.push("code has an invalid format".to_string());
    }
    if req.rate.is_empty() {
        violations.push("rate is required".to_string());
    } else if !is_rate_format(&req.rate) {
        violations.push("rate has an invalid format".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user_id = auth_user.user_id;
    let business_id = match caller_business(&service, &auth_user, None, true).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .set_rate(business_id, user_id, &req.code, &req.rate)
        .await
    {
        Ok(rate) => json_response(
            StatusCode::OK,
            &dto::SetExchangeRateResponse {
                rate: Some(Box::new(rate_to_dto(rate))),
            },
        ),
        Err(error) => rate_error(error, "Failed to set the exchange rate"),
    }
}

async fn clear_exchange_rate(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(code): Path<String>,
) -> Response {
    if !code.is_empty() && !is_currency_code_format(&code) {
        return validation_error_response(vec!["code has an invalid format".to_string()]);
    }
    let user_id = auth_user.user_id;
    let business_id = match caller_business(&service, &auth_user, None, true).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.clear_rate(business_id, user_id, &code).await {
        Ok(rate) => json_response(
            StatusCode::OK,
            &dto::ClearExchangeRateResponse {
                rate: Some(Box::new(rate_to_dto(rate))),
            },
        ),
        Err(error) => rate_error(error, "Failed to clear the exchange rate"),
    }
}

async fn list_exchange_rate_changes(
    State(service): State<Arc<CurrencyService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(code): Path<String>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let page_size = if first_query_value(raw_query.as_deref(), "page_size").is_some() {
        match parse_query_i32(raw_query.as_deref(), "page_size") {
            Ok(value) => Some(value),
            Err(response) => return response,
        }
    } else {
        None
    };
    let before_id = if first_query_value(raw_query.as_deref(), "before_id").is_some() {
        match parse_query_i64(raw_query.as_deref(), "before_id") {
            Ok(value) => Some(value),
            Err(response) => return response,
        }
    } else {
        None
    };
    let mut violations = Vec::new();
    if !code.is_empty() && !is_currency_code_format(&code) {
        violations.push("code has an invalid format".to_string());
    }
    if let Some(value) = page_size {
        if value < 1 {
            violations.push("page_size must be greater than or equal to 1".to_string());
        }
        if value > 100 {
            violations.push("page_size must be less than or equal to 100".to_string());
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match caller_business(&service, &auth_user, None, false).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .rate_changes(
            business_id,
            &code,
            before_id.unwrap_or(0),
            page_size.unwrap_or(0),
        )
        .await
    {
        Ok((changes, next)) => {
            let changes = changes
                .into_iter()
                .map(|change| dto::ExchangeRateChange {
                    id: change.id,
                    previous_rate: optional_string(change.previous_rate),
                    rate: optional_string(change.rate),
                    source: change.source,
                    changed_by: if change.changed_by > 0 {
                        Some(change.changed_by)
                    } else {
                        None
                    },
                    changed_at: format_time(change.changed_at),
                })
                .collect();
            json_response(
                StatusCode::OK,
                &dto::ListExchangeRateChangesResponse {
                    changes,
                    next_before_id: if next > 0 { Some(next) } else { None },
                },
            )
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to list exchange rate changes",
        ),
    }
}

#[cfg(test)]
mod settings_tests;
