use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::app::v1::types::{App, ListAppsRequest, ListAppsResponse};

use crate::application::AppsService;

pub fn router(service: Arc<AppsService>) -> Router {
    Router::new()
        .route("/hub/app/v1/apps", get(list_apps))
        .with_state(service)
}

async fn list_apps(
    State(service): State<Arc<AppsService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListAppsRequest::default();
    let apps = match service
        .get_visible_apps_for_user(
            auth_user.business_id,
            auth_user.user_id,
            auth_user.effective_access.as_ref(),
        )
        .await
    {
        Ok(apps) => apps,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to load apps")
        }
    };
    json_response(
        StatusCode::OK,
        &ListAppsResponse {
            apps: apps
                .into_iter()
                .map(|app| App {
                    id: app.id,
                    name: app.name,
                    description: app.description,
                    icon: app.icon,
                    is_enabled: app.is_enabled,
                })
                .collect(),
        },
    )
}
