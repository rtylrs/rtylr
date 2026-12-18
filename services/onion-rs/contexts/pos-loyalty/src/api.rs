use std::sync::Arc;

use axum::extract::{RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    first_query_value, json_response, onekit_error_response, validation_error_response,
};
use voxie_contracts::contracts::pos::loyalty::v1::types::{
    EarnPointsRequest, EarnPointsResponse, GetLoyaltyBalanceRequest, GetLoyaltyBalanceResponse,
    GetLoyaltyConfigRequest, GetLoyaltyConfigResponse, ListLoyaltyTransactionsRequest,
    ListLoyaltyTransactionsResponse, LoyaltyConfig, LoyaltyTransaction, RedeemPointsRequest,
    RedeemPointsResponse, UpdateLoyaltyConfigRequest, UpdateLoyaltyConfigResponse,
};

use crate::application::LoyaltyService;
use crate::domain::{EarnPointsInput, LoyaltyError, RedeemPointsInput, UpdateLoyaltyConfigInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<LoyaltyService>) -> Router {
    Router::new()
        .route(
            "/pos/loyalty/v1/config",
            get(get_loyalty_config).put(update_loyalty_config),
        )
        .route(
            "/pos/loyalty/v1/transactions",
            get(list_loyalty_transactions),
        )
        .route("/pos/loyalty/v1/earn", axum::routing::post(earn_points))
        .route("/pos/loyalty/v1/redeem", axum::routing::post(redeem_points))
        .route("/pos/loyalty/v1/balance", get(get_loyalty_balance))
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn resolve_business(service: &LoyaltyService, auth_user: &AuthUser) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn parse_optional_query_i64(raw_query: Option<&str>, key: &str) -> Result<Option<i64>, Response> {
    match first_query_value(raw_query, key) {
        None => Ok(None),
        Some(value) => value.parse::<i64>().map(Some).map_err(|_| {
            onekit_error_response(
                StatusCode::BAD_REQUEST,
                &format!("invalid query parameter {key}: must be an integer"),
            )
        }),
    }
}

async fn get_loyalty_config(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetLoyaltyConfigRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.get_config(business_id).await {
        Ok(config) => json_response(
            StatusCode::OK,
            &GetLoyaltyConfigResponse {
                config: Some(Box::new(LoyaltyConfig {
                    id: config.id,
                    business_id: config.business_id,
                    is_enabled: config.is_enabled,
                    points_per_dollar: config.points_per_dollar,
                    redemption_rate: config.redemption_rate,
                    min_redeem_points: config.min_redeem_points,
                    created_at: format_time(config.created_at),
                    updated_at: format_time(config.updated_at),
                })),
            },
        ),
        Err(LoyaltyError::ConfigNotFound) => {
            json_response(StatusCode::OK, &GetLoyaltyConfigResponse { config: None })
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to get loyalty config",
        ),
    }
}

async fn update_loyalty_config(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: UpdateLoyaltyConfigRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.points_per_dollar {
        None => violations.push("points_per_dollar is required".to_string()),
        Some(value) if value <= 0.0 => {
            violations.push("points_per_dollar must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if req.redemption_rate < 0.0 {
        violations.push("redemption_rate must be greater than or equal to 0".to_string());
    }
    match req.min_redeem_points {
        None => violations.push("min_redeem_points is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("min_redeem_points must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let points_per_dollar = req.points_per_dollar.unwrap_or(0.0);
    let min_redeem_points = req.min_redeem_points.unwrap_or(0);
    if points_per_dollar < 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "points_per_dollar must be non-negative",
        );
    }
    if req.redemption_rate < 0.0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "redemption_rate must be non-negative",
        );
    }
    if min_redeem_points < 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "min_redeem_points must be non-negative",
        );
    }
    if service
        .update_config(&UpdateLoyaltyConfigInput {
            business_id,
            is_enabled: req.is_enabled,
            points_per_dollar,
            redemption_rate: req.redemption_rate,
            min_redeem_points,
        })
        .await
        .is_err()
    {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update loyalty config",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateLoyaltyConfigResponse {
            message: "Loyalty config updated successfully".to_string(),
        },
    )
}

async fn list_loyalty_transactions(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let customer_id = match parse_optional_query_i64(raw_query.as_deref(), "customer_id") {
        Ok(value) => value.unwrap_or(0),
        Err(response) => return response,
    };
    let _ = ListLoyaltyTransactionsRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if customer_id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "customer_id is required");
    }
    let transactions = match service.list_transactions(business_id, customer_id).await {
        Ok(transactions) => transactions,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list transactions",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListLoyaltyTransactionsResponse {
            transactions: transactions
                .into_iter()
                .map(|transaction| LoyaltyTransaction {
                    id: transaction.id,
                    business_id: transaction.business_id,
                    customer_id: transaction.customer_id,
                    order_id: transaction.order_id.unwrap_or(0),
                    r#type: transaction.transaction_type,
                    points: transaction.points,
                    balance_after: transaction.balance_after,
                    note: transaction.note.unwrap_or_default(),
                    created_at: format_time(transaction.created_at),
                })
                .collect(),
        },
    )
}

async fn earn_points(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: EarnPointsRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.customer_id {
        None => violations.push("customer_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("customer_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.order_id {
        None => violations.push("order_id is required".to_string()),
        Some(value) if value <= 0 => violations.push("order_id must be greater than 0".to_string()),
        Some(_) => {}
    }
    match req.points {
        None => violations.push("points is required".to_string()),
        Some(value) if value <= 0 => violations.push("points must be greater than 0".to_string()),
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let customer_id = req.customer_id.unwrap_or(0);
    let order_id = req.order_id.unwrap_or(0);
    if customer_id == 0 || order_id == 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "customer_id and order_id are required",
        );
    }
    match service
        .earn_points(&EarnPointsInput {
            business_id,
            customer_id,
            order_id: Some(order_id),
            points: req.points.unwrap_or(0),
        })
        .await
    {
        Ok(id) => json_response(
            StatusCode::OK,
            &EarnPointsResponse {
                transaction_id: id,
                message: "Points earned successfully".to_string(),
            },
        ),
        Err(error @ LoyaltyError::OrderRequired)
        | Err(error @ LoyaltyError::OrderNotPaid)
        | Err(error @ LoyaltyError::OrderAlreadyEarned) => {
            onekit_error_response(StatusCode::CONFLICT, &error.to_string())
        }
        Err(_) => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to earn points"),
    }
}

async fn redeem_points(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: RedeemPointsRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    match req.customer_id {
        None => violations.push("customer_id is required".to_string()),
        Some(value) if value <= 0 => {
            violations.push("customer_id must be greater than 0".to_string())
        }
        Some(_) => {}
    }
    match req.points {
        None => violations.push("points is required".to_string()),
        Some(value) if value <= 0 => violations.push("points must be greater than 0".to_string()),
        Some(_) => {}
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let customer_id = req.customer_id.unwrap_or(0);
    let points = req.points.unwrap_or(0);
    if customer_id == 0 || points <= 0 {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "customerId and positive points are required",
        );
    }
    match service
        .redeem_points(&RedeemPointsInput {
            business_id,
            customer_id,
            points,
        })
        .await
    {
        Ok(id) => json_response(
            StatusCode::OK,
            &RedeemPointsResponse {
                transaction_id: id,
                message: "Points redeemed successfully".to_string(),
            },
        ),
        Err(LoyaltyError::LoyaltyNotEnabled) => {
            onekit_error_response(StatusCode::CONFLICT, "Loyalty program is disabled")
        }
        Err(LoyaltyError::MinRedeemNotReached) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Minimum redeem points not reached")
        }
        Err(LoyaltyError::InsufficientPoints) => {
            onekit_error_response(StatusCode::BAD_REQUEST, "Insufficient loyalty points")
        }
        Err(_) => {
            onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to redeem points")
        }
    }
}

async fn get_loyalty_balance(
    State(service): State<Arc<LoyaltyService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let customer_id = match parse_optional_query_i64(raw_query.as_deref(), "customer_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let req = GetLoyaltyBalanceRequest { customer_id };
    match req.customer_id {
        None => return validation_error_response(vec!["customer_id is required".to_string()]),
        Some(value) if value <= 0 => {
            return validation_error_response(
                vec!["customer_id must be greater than 0".to_string()],
            )
        }
        Some(_) => {}
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = req.customer_id.unwrap_or(0);
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "customer_id is required");
    }
    let balance = match service.get_balance(business_id, id).await {
        Ok(balance) => balance,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get balance",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetLoyaltyBalanceResponse {
            customer_id: id,
            balance,
        },
    )
}
