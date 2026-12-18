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
use voxie_contracts::contracts::pager::v1::types::GetPublicVenueResponse;

pub fn public_router(service: Pager) -> Router {
    Router::new()
        .route("/pager/v1/public/venues/{slug}", get(venue))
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
        Err(PagerError::VenueNotFound) => json_response(
            StatusCode::NOT_FOUND,
            &ErrorBody {
                message: "This pager link is not active",
                code: "venue_not_found",
            },
        ),
        Err(PagerError::Internal) => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &ErrorBody {
                message: "Something went wrong, please try again",
                code: "internal",
            },
        ),
    }
}
