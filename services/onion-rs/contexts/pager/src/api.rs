use crate::{application::Pager, domain::PagerError};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    middleware::from_fn_with_state,
    response::Response,
    routing::get,
    Router,
};
use onion_platform::{
    http::json_response,
    rate_limit::{enforce, RouteLimit},
};
use std::{sync::Arc, time::Duration};
use voxie_contracts::contracts::pager::v1::types::{
    GetPublicVenueResponse, GetPushKeyResponse, GetSettingsResponse,
};

pub fn staff_router(service: Pager) -> Router {
    Router::new()
        .route("/pager/v1/settings", get(settings))
        .with_state(service)
}

async fn settings(
    State(service): State<Pager>,
    axum::Extension(user): axum::Extension<onion_platform::auth::AuthUser>,
) -> Response {
    let s = match service.settings(&user).await {
        Ok(settings) => settings,
        Err(error) => return pager_error(error),
    };
    json_response(
        StatusCode::OK,
        &GetSettingsResponse {
            enabled: s.enabled,
            label_mode: s.label_mode,
            review_url: s.review_url,
            prep_minutes: s.prep_minutes.into(),
            customer_numbers: s.customer_numbers,
            ringtone: s.ringtone,
            menu_orders: s.menu_orders,
            menu_order_types: s.menu_order_types,
            counter_orders: s.counter_orders,
            orders_per_15min: s.orders_per_15min.into(),
            busy_extra_minutes: s.busy_extra_minutes.into(),
            busy_until: s
                .busy_until
                .map(|date| date.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
                .unwrap_or_default(),
        },
    )
}

async fn push_key(State(service): State<Pager>) -> Response {
    json_response(
        StatusCode::OK,
        &GetPushKeyResponse {
            public_key: service.push_key,
        },
    )
}

pub fn public_router(service: Pager) -> Router {
    Router::new()
        .route("/pager/v1/public/venues/{slug}", get(venue))
        .route("/pager/v1/public/push-key", get(push_key))
        .route_layer(from_fn_with_state(
            Arc::new(RouteLimit::new(60, Duration::from_secs(60))),
            enforce,
        ))
        .with_state(service)
}

#[derive(serde::Serialize)]
struct ErrorBody {
    message: &'static str,
    code: &'static str,
}

async fn venue(State(service): State<Pager>, Path(slug): Path<String>) -> Response {
    match service.public_venue(&slug).await {
        Ok(venue) => json_response(
            StatusCode::OK,
            &GetPublicVenueResponse {
                name: venue.name,
                logo_url: venue.logo_url,
                enabled: venue.enabled,
                customer_numbers: venue.customer_numbers,
            },
        ),
        Err(error) => pager_error(error),
    }
}

fn pager_error(error: PagerError) -> Response {
    match error {
        PagerError::Forbidden => json_response(
            StatusCode::FORBIDDEN,
            &ErrorBody {
                message: "You don't have permission to access this resource",
                code: "forbidden",
            },
        ),
        PagerError::VenueNotFound => json_response(
            StatusCode::NOT_FOUND,
            &ErrorBody {
                message: "This pager link is not active",
                code: "venue_not_found",
            },
        ),
        PagerError::Internal => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &ErrorBody {
                message: "Something went wrong, please try again",
                code: "internal",
            },
        ),
    }
}
