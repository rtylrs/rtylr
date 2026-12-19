use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::Router;
use onion_platform::http::{contract_body, json_response};
use voxie_contracts::contracts::hub::settings::compat::v1::types as dto;

use crate::application::EmailTestService;

pub fn router(service: Arc<EmailTestService>) -> Router {
    Router::new()
        .route("/hub/settings/email/test", post(test_email))
        .with_state(service)
}

async fn test_email(State(service): State<Arc<EmailTestService>>, request: Request) -> Response {
    let req: dto::TestEmailBody = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let _ = req;
    json_response(
        StatusCode::OK,
        &dto::TestEmailResponse {
            data: service.verify_connection(),
        },
    )
}
