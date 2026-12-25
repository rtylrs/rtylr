use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::portal::v1::types::{
    GetGuidePreferencesResponse, GuidePreferences, SaveGuidePreferencesRequest,
    SaveGuidePreferencesResponse,
};

use crate::api::{decode_json, internal_error, read_body, signed_in};
use crate::guide::{self, Guide, GuideChange, GuideStore};

pub fn router(store: Arc<dyn GuideStore>) -> Router {
    Router::new()
        .route("/portal/guide", get(get_guide).put(save_guide))
        .with_state(store)
}

pub(crate) fn change_from_request(request: &SaveGuidePreferencesRequest) -> GuideChange {
    GuideChange {
        enabled: request.enabled,
        dismiss: request.dismiss.clone(),
        restore: request.restore.clone(),
        restore_all: request.restore_all.unwrap_or(false),
        intro_seen: request.intro_seen,
    }
}

pub(crate) fn to_wire(guide: &Guide) -> GuidePreferences {
    GuidePreferences {
        enabled: guide.enabled,
        dismissed: guide.dismissed.clone(),
        intro_seen: guide.intro_seen,
    }
}

/// The store reports a refused change and a failed query the same way, so the
/// rules run again on the stored value to tell which one happened. A refused
/// change is never saved, which means it is refused again here.
fn change_failure(current: Result<Guide, String>, change: GuideChange) -> Response {
    match current.map(|current| guide::apply(current, change)) {
        Ok(Err(message)) => onekit_error_response(StatusCode::BAD_REQUEST, &message),
        Ok(Ok(_)) | Err(_) => internal_error(),
    }
}

async fn get_guide(
    State(store): State<Arc<dyn GuideStore>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user_id = match signed_in(auth_user) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let saved = match store.guide(user_id).await {
        Ok(saved) => saved,
        Err(_) => return internal_error(),
    };
    json_response(
        StatusCode::OK,
        &GetGuidePreferencesResponse {
            guide: Some(Box::new(to_wire(&saved))),
        },
    )
}

async fn save_guide(
    State(store): State<Arc<dyn GuideStore>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SaveGuidePreferencesRequest = match decode_json(&bytes) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let user_id = match signed_in(auth_user) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let change = change_from_request(&req);
    let saved = match store.change_guide(user_id, change.clone()).await {
        Ok(saved) => saved,
        Err(_) => return change_failure(store.guide(user_id).await, change),
    };
    json_response(
        StatusCode::OK,
        &SaveGuidePreferencesResponse {
            guide: Some(Box::new(to_wire(&saved))),
        },
    )
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::json;
    use voxie_contracts::contracts::hub::portal::v1::types::{
        GetGuidePreferencesResponse, SaveGuidePreferencesRequest, SaveGuidePreferencesResponse,
    };

    use super::*;

    fn request(value: serde_json::Value) -> SaveGuidePreferencesRequest {
        serde_json::from_value(value).expect("request")
    }

    fn ids(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn request_with_only_enabled_changes_nothing_else() {
        let change = change_from_request(&request(json!({"enabled": false})));
        assert_eq!(change.enabled, Some(false));
        assert!(change.dismiss.is_empty());
        assert!(change.restore.is_empty());
        assert!(!change.restore_all);
        assert_eq!(change.intro_seen, None);
    }

    #[test]
    fn request_carries_dismiss_restore_and_restore_all() {
        let change = change_from_request(&request(json!({
            "dismiss": ["hub.a"],
            "restore": ["hub.b"],
            "restore_all": true,
            "intro_seen": true,
        })));
        assert_eq!(change.enabled, None);
        assert_eq!(change.dismiss, ids(&["hub.a"]));
        assert_eq!(change.restore, ids(&["hub.b"]));
        assert!(change.restore_all);
        assert_eq!(change.intro_seen, Some(true));
    }

    #[test]
    fn wire_shape_matches_stored_guide() {
        let wire = to_wire(&Guide {
            enabled: true,
            dismissed: ids(&["hub.b", "hub.a"]),
            intro_seen: true,
        });
        assert!(wire.enabled);
        assert_eq!(wire.dismissed, ids(&["hub.b", "hub.a"]));
        assert!(wire.intro_seen);
    }

    // The generated types leave default values out of the JSON, so a client
    // has to read a missing `enabled` or `intro_seen` as false and a missing
    // `dismissed` as empty.
    #[test]
    fn switched_off_guide_with_nothing_dismissed_serializes_without_keys() {
        let wire = to_wire(&Guide {
            enabled: false,
            dismissed: vec![],
            intro_seen: false,
        });
        let read = GetGuidePreferencesResponse {
            guide: Some(Box::new(wire.clone())),
        };
        let saved = SaveGuidePreferencesResponse {
            guide: Some(Box::new(wire)),
        };
        assert_eq!(serde_json::to_value(read).unwrap(), json!({"guide": {}}));
        assert_eq!(serde_json::to_value(saved).unwrap(), json!({"guide": {}}));
    }

    #[test]
    fn a_change_the_rules_reject_is_a_bad_request() {
        let change = GuideChange {
            dismiss: ids(&["Not A Topic"]),
            ..GuideChange::default()
        };
        let response = change_failure(Ok(Guide::default()), change);
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[test]
    fn a_store_failure_is_an_internal_error() {
        for current in [Ok(Guide::default()), Err("connection lost".to_string())] {
            let response = change_failure(current, GuideChange::default());
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        }
    }
}
