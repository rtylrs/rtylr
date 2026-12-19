use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::Extension;
use axum::Router;
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::activity::v1::types::{ActivityEntry, ListActivityResponse};

use crate::application::ActivityService;

pub fn router(service: Arc<ActivityService>) -> Router {
    Router::new()
        .route("/hub/activity/v1/activity", get(list_activity))
        .with_state(service)
}

async fn list_activity(
    State(service): State<Arc<ActivityService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    if !auth_user.has_dashboard_permission("hub:audit:view") {
        return onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        );
    }

    let business_id = match service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::FORBIDDEN,
                "You don't have permission to access this resource",
            )
        }
    };

    let mut limit: i32 = 0;
    let mut offset: i32 = 0;
    if let Some(query) = request.uri().query() {
        let mut values: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            values
                .entry(key.into_owned())
                .or_insert_with(|| value.into_owned());
        }
        if let Some(raw_limit) = values.get("limit") {
            match raw_limit.parse::<i32>() {
                Ok(value) => limit = value,
                Err(_) => {
                    return onekit_error_response(
                        StatusCode::BAD_REQUEST,
                        "invalid query parameter limit: must be a 32-bit integer",
                    )
                }
            }
        }
        if let Some(raw_offset) = values.get("offset") {
            match raw_offset.parse::<i32>() {
                Ok(value) => offset = value,
                Err(_) => {
                    return onekit_error_response(
                        StatusCode::BAD_REQUEST,
                        "invalid query parameter offset: must be a 32-bit integer",
                    )
                }
            }
        }
    }
    if limit <= 0 {
        limit = 50;
    }
    if limit > 200 {
        limit = 200;
    }
    if offset < 0 {
        offset = 0;
    }

    let page = match service.list_activity(business_id, "", limit, offset).await {
        Ok(page) => page,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list activity",
            )
        }
    };

    let activities = page
        .entries
        .into_iter()
        .map(|entry| ActivityEntry {
            id: entry.id,
            owner_id: entry.owner_id,
            app: entry.app,
            entity_type: entry.entity_type,
            entity_id: entry.entity_id,
            action: entry.action,
            description: entry.description,
            user_id: entry.user_id,
            user_name: entry.user_name,
            created_at: entry
                .created_at
                .map(|created| created.format("%Y-%m-%dT%H:%M:%SZ").to_string())
                .unwrap_or_else(|| "0001-01-01T00:00:00Z".to_string()),
        })
        .collect();
    let total = if page.total > i32::MAX as i64 {
        i32::MAX
    } else {
        page.total as i32
    };
    json_response(StatusCode::OK, &ListActivityResponse { activities, total })
}
