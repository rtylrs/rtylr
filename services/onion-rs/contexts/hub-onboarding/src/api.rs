use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::patch;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::team::onboarding::v1::types::{
    MarkOnboardedRequest, MarkOnboardedResponse,
};

use crate::application::OnboardingService;

const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<OnboardingService>) -> Router {
    Router::new()
        .route("/hub/team/onboarding/v1/onboarded", patch(mark_onboarded))
        .with_state(service)
}

async fn mark_onboarded(
    State(service): State<Arc<OnboardingService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = MarkOnboardedRequest::default();
    if auth_user.user_id <= 0 {
        return onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED);
    }
    if service.mark_onboarded(auth_user.user_id).await.is_err() {
        return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to update");
    }
    json_response(
        StatusCode::OK,
        &MarkOnboardedResponse {
            message: "Onboarding complete".to_string(),
        },
    )
}
