use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::erp::price_list::v1::types::{
    CreatePriceListRequest, CreatePriceListResponse, ListPriceListsRequest, ListPriceListsResponse,
    PriceList,
};

use crate::application::PriceListService;
use crate::domain::PriceListInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<PriceListService>) -> Router {
    Router::new()
        .route(
            "/erp/price-list/v1/price-lists",
            get(list_price_lists).post(create_price_list),
        )
        .with_state(service)
}

fn permission_denied() -> Response {
    onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string())
}

fn price_list_payload(price_list: crate::domain::PriceList) -> PriceList {
    PriceList {
        id: price_list.id,
        owner_id: price_list.owner_id,
        name: price_list.name,
        currency: price_list.currency,
        is_default: price_list.is_default,
        created_at: format_time(price_list.created_at),
        updated_at: format_time(price_list.updated_at),
    }
}

fn parse_query_pairs(query: Option<&str>) -> std::collections::HashMap<String, String> {
    let mut values = std::collections::HashMap::new();
    if let Some(query) = query {
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            values
                .entry(key.into_owned())
                .or_insert_with(|| value.into_owned());
        }
    }
    values
}

fn parse_i64_param(
    values: &std::collections::HashMap<String, String>,
    name: &str,
) -> Result<(), Response> {
    if let Some(raw) = values.get(name) {
        if raw.parse::<i64>().is_err() {
            let message = format!("invalid query parameter {name}: must be an integer");
            return Err(onekit_error_response(StatusCode::BAD_REQUEST, &message));
        }
    }
    Ok(())
}

async fn list_price_lists(
    State(service): State<Arc<PriceListService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let values = parse_query_pairs(request.uri().query());
    if let Err(response) = parse_i64_param(&values, "limit") {
        return response;
    }
    if let Err(response) = parse_i64_param(&values, "offset") {
        return response;
    }
    let _ = ListPriceListsRequest::default();

    if auth_user.user_id == 0 {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    if !auth_user.has_app_permission("erp", "erp:price_lists:view") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let lists = match service.list_price_lists(business_id).await {
        Ok(lists) => lists,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list price lists",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListPriceListsResponse {
            price_lists: lists.into_iter().map(price_list_payload).collect(),
            has_more: false,
            limit: 0,
            offset: 0,
            total: 0,
        },
    )
}

async fn create_price_list(
    State(service): State<Arc<PriceListService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let (_parts, body) = request.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        }
    };
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    let req: CreatePriceListRequest = match trimmed {
        None => CreatePriceListRequest::default(),
        Some(start) if &bytes[start..] == b"null" => CreatePriceListRequest::default(),
        Some(_) => match serde_json::from_slice::<CreatePriceListRequest>(&bytes) {
            Ok(value) => value,
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        },
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    if auth_user.user_id == 0 {
        return onekit_error_response(StatusCode::UNAUTHORIZED, "unauthorized");
    }
    if !auth_user.has_app_permission("erp", "erp:price_lists:manage") {
        return permission_denied();
    }
    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => return permission_denied(),
    };
    let id = match service
        .create_price_list(
            business_id,
            PriceListInput {
                name: req.name.trim().to_string(),
                currency: req.currency,
                is_default: req.is_default,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create price list",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreatePriceListResponse {
            price_list_id: id,
            message: "Price list created successfully".to_string(),
        },
    )
}
