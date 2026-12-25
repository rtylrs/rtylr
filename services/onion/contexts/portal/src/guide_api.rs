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
use crate::guide::{Guide, GuideChange, GuideError, GuideStore};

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

/// A storage failure's detail goes to the server log, not to the caller.
fn failure(error: GuideError) -> (StatusCode, String) {
    match error {
        GuideError::Rejected(message) => (StatusCode::BAD_REQUEST, message),
        GuideError::Storage(detail) => {
            eprintln!("Failed to save guide preferences: {detail}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal server error".to_string(),
            )
        }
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
        Err(detail) => {
            eprintln!("Failed to read guide preferences: {detail}");
            return internal_error();
        }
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
    let saved = match store.change_guide(user_id, change_from_request(&req)).await {
        Ok(saved) => saved,
        Err(error) => {
            let (status, message) = failure(error);
            return onekit_error_response(status, &message);
        }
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
    fn a_rejected_change_is_a_bad_request_with_the_rule_message() {
        let (status, message) = failure(GuideError::Rejected("invalid guide topic id: x".into()));
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(message, "invalid guide topic id: x");
    }

    #[test]
    fn a_storage_failure_is_an_internal_error_without_its_detail() {
        let (status, message) = failure(GuideError::Storage("SELECT failed".into()));
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(message, "internal server error");
    }
}
