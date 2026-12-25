use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response};
use voxie_contracts::contracts::hub::portal::v1::types::{
    GetPortalLayoutResponse, PortalArrangement, PortalLayout, ResetPortalLayoutRequest,
    ResetPortalLayoutResponse, SavePortalLayoutRequest, SavePortalLayoutResponse,
};

use crate::application::PortalService;
use crate::domain::{self, area, Arrangement, Layout};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;

pub fn router(service: Arc<PortalService>) -> Router {
    Router::new()
        .route("/portal/layout", get(get_layout).put(save_layout))
        .route("/portal/layout/reset", post(reset_layout))
        .with_state(service)
}

pub(crate) async fn read_body(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

pub(crate) fn decode_json<T: serde::de::DeserializeOwned + Default>(
    bytes: &[u8],
) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .or_else(|_| {
                let value: serde_json::Value = serde_json::from_slice(bytes)?;
                let stripped = strip_nulls(value);
                if stripped.is_null() {
                    return Ok(T::default());
                }
                serde_json::from_value::<T>(stripped)
            })
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

fn strip_nulls(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(object) => serde_json::Value::Object(
            object
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, value)| (key, strip_nulls(value)))
                .collect(),
        ),
        serde_json::Value::Array(items) => serde_json::Value::Array(
            items
                .into_iter()
                .map(|item| {
                    if item.is_null() {
                        serde_json::Value::String(String::new())
                    } else {
                        strip_nulls(item)
                    }
                })
                .collect(),
        ),
        other => other,
    }
}

pub(crate) fn signed_in(auth_user: Option<Extension<AuthUser>>) -> Result<i64, Response> {
    auth_user
        .map(|Extension(user)| user.user_id)
        .filter(|user_id| *user_id > 0)
        .ok_or_else(|| {
            onekit_error_response(
                StatusCode::FORBIDDEN,
                "You don't have permission to access this resource",
            )
        })
}

fn to_domain(arrangement: &PortalArrangement) -> Arrangement {
    Arrangement {
        top: arrangement.top.clone(),
        bottom: arrangement.bottom.clone(),
        hidden: arrangement.hidden.clone(),
    }
}

fn from_domain(arrangement: &Arrangement, customized: bool) -> PortalArrangement {
    PortalArrangement {
        top: arrangement.top.clone(),
        bottom: arrangement.bottom.clone(),
        hidden: arrangement.hidden.clone(),
        customized,
    }
}

fn layout_proto(saved: &Layout) -> PortalLayout {
    let rail_area = area(domain::RAIL).expect("rail area");
    let workspace_area = area(domain::WORKSPACE).expect("workspace area");
    let rail = rail_area.resolve(saved.saved(domain::RAIL));
    let workspace = workspace_area.resolve(saved.saved(domain::WORKSPACE));
    PortalLayout {
        rail: Some(Box::new(from_domain(
            &rail,
            saved.saved(domain::RAIL).is_some(),
        ))),
        workspace: Some(Box::new(from_domain(
            &workspace,
            saved.saved(domain::WORKSPACE).is_some(),
        ))),
    }
}

async fn get_layout(
    State(service): State<Arc<PortalService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user_id = match signed_in(auth_user) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let saved = match service.get_layout(user_id).await {
        Ok(saved) => saved,
        Err(_) => return internal_error(),
    };
    json_response(
        StatusCode::OK,
        &GetPortalLayoutResponse {
            layout: Some(Box::new(layout_proto(&saved))),
        },
    )
}

async fn save_layout(
    State(service): State<Arc<PortalService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: SavePortalLayoutRequest = match decode_json(&bytes) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let user_id = match signed_in(auth_user) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let rail = req.rail.as_deref().map(to_domain);
    let workspace = req.workspace.as_deref().map(to_domain);
    let saved = match service.save_layout(user_id, rail, workspace).await {
        Ok(saved) => saved,
        Err(_) => return internal_error(),
    };
    json_response(
        StatusCode::OK,
        &SavePortalLayoutResponse {
            layout: Some(Box::new(layout_proto(&saved))),
        },
    )
}

async fn reset_layout(
    State(service): State<Arc<PortalService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let bytes = match read_body(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: ResetPortalLayoutRequest = match decode_json(&bytes) {
        Ok(req) => req,
        Err(response) => return response,
    };
    let user_id = match signed_in(auth_user) {
        Ok(user_id) => user_id,
        Err(response) => return response,
    };
    let name = req.area.trim().to_lowercase();
    if !name.is_empty() && area(&name).is_none() {
        return onekit_error_response(
            StatusCode::BAD_REQUEST,
            "area must be rail, workspace or empty",
        );
    }
    let saved = match service.reset_layout(user_id, &name).await {
        Ok(saved) => saved,
        Err(_) => return internal_error(),
    };
    json_response(
        StatusCode::OK,
        &ResetPortalLayoutResponse {
            layout: Some(Box::new(layout_proto(&saved))),
        },
    )
}

pub(crate) fn internal_error() -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "internal server error")
}
