use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::pos::reason::v1::types::{
    GetReasonListRequest, GetReasonListResponse, Reason, ReasonList, SaveReasonListRequest,
    SaveReasonListResponse,
};

use crate::application::ReasonsService;
use crate::domain::{self, Reason as DomainReason, ReasonError, SaveInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const MANAGER_PERMISSION: &str = "hub:business:settings:manage";
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<ReasonsService>) -> Router {
    Router::new()
        .route(
            "/pos/reason/v1/lists/{kind}",
            get(get_reason_list).put(save_reason_list),
        )
        .with_state(service)
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_blank(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_blank(bytes) {
        return Ok(T::default());
    }
    match serde_json::from_slice::<Option<T>>(bytes) {
        Ok(Some(value)) => Ok(value),
        Ok(None) => Ok(T::default()),
        Err(_) => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid request body",
        )),
    }
}

async fn resolve_caller(
    service: &ReasonsService,
    auth_user: &AuthUser,
    permission: Option<&str>,
) -> Result<(i64, i64), Response> {
    if let Some(permission) = permission {
        if !auth_user.has_dashboard_permission(permission) {
            return Err(onekit_error_response(
                StatusCode::FORBIDDEN,
                PERMISSION_DENIED,
            ));
        }
    }
    if auth_user.user_id <= 0 {
        return Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ));
    }
    let business_id = service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))?;
    Ok((auth_user.user_id, business_id))
}

fn validate_kind(kind: &str, violations: &mut Vec<String>) {
    if kind.is_empty() {
        violations.push("kind is required".to_string());
    }
    let length = kind.chars().count();
    if !(1..=32).contains(&length) {
        violations.push("kind must be between 1 and 32 characters".to_string());
    }
}

fn reason_error(error: ReasonError) -> Response {
    match &error {
        ReasonError::UnknownKind => {
            onekit_error_response(StatusCode::NOT_FOUND, "Reason list not found")
        }
        ReasonError::VersionConflict => onekit_error_response(
            StatusCode::CONFLICT,
            "Someone saved these reasons since you opened them. Reload to see their changes.",
        ),
        ReasonError::TooManyReasons
        | ReasonError::ReasonShape
        | ReasonError::UnknownCode
        | ReasonError::LabelLength
        | ReasonError::DuplicateReason
        | ReasonError::ReservedReason => {
            onekit_error_response(StatusCode::BAD_REQUEST, &error.to_string())
        }
        ReasonError::Other(_) => {
            eprintln!("Failed to read or save a reason list: {error}");
            onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to read or save the reasons",
            )
        }
    }
}

fn to_contract_list(list: domain::List) -> ReasonList {
    let built_in = domain::built_in(&list.kind);
    ReasonList {
        kind: list.kind,
        version: list.version,
        reasons: list
            .reasons
            .into_iter()
            .map(|reason| Reason {
                code: reason.code,
                label: reason.label,
            })
            .collect(),
        built_in,
    }
}

async fn get_reason_list(
    State(service): State<Arc<ReasonsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(kind): Path<String>,
) -> Response {
    let req = GetReasonListRequest { kind };
    let mut violations = Vec::new();
    validate_kind(&req.kind, &mut violations);
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let (_, business_id) = match resolve_caller(&service, &auth_user, None).await {
        Ok(caller) => caller,
        Err(response) => return response,
    };
    let list = match service.get(business_id, &req.kind).await {
        Ok(list) => list,
        Err(error) => return reason_error(error),
    };
    json_response(
        StatusCode::OK,
        &GetReasonListResponse {
            list: Some(Box::new(to_contract_list(list))),
        },
    )
}

async fn save_reason_list(
    State(service): State<Arc<ReasonsService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(kind): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: SaveReasonListRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    req.kind = kind;

    let mut violations = Vec::new();
    validate_kind(&req.kind, &mut violations);
    if let Some(body) = &req.body {
        let mut body_violations = Vec::new();
        for reason in &body.reasons {
            let mut reason_violations = Vec::new();
            if let Some(code) = &reason.code {
                let length = code.chars().count();
                if length > 64 {
                    reason_violations.push("code must be between 0 and 64 characters".to_string());
                }
            }
            if let Some(label) = &reason.label {
                let length = label.chars().count();
                if length > 120 {
                    reason_violations
                        .push("label must be between 0 and 120 characters".to_string());
                }
            }
            if !reason_violations.is_empty() {
                body_violations.push(format!("reasons: {}", reason_violations.join("; ")));
            }
        }
        if !body_violations.is_empty() {
            violations.push(format!("body: {}", body_violations.join("; ")));
        }
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }

    let (user_id, business_id) =
        match resolve_caller(&service, &auth_user, Some(MANAGER_PERMISSION)).await {
            Ok(caller) => caller,
            Err(response) => return response,
        };
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "The reasons are required");
    };
    let reasons = body
        .reasons
        .iter()
        .map(|reason| DomainReason {
            code: reason.code.clone().unwrap_or_default(),
            label: reason.label.clone().unwrap_or_default(),
        })
        .collect();
    let list = match service
        .save(SaveInput {
            business_id,
            user_id,
            kind: req.kind,
            base_version: body.base_version,
            reasons,
        })
        .await
    {
        Ok(list) => list,
        Err(error) => return reason_error(error),
    };
    json_response(
        StatusCode::OK,
        &SaveReasonListResponse {
            list: Some(Box::new(to_contract_list(list))),
        },
    )
}

#[cfg(test)]
mod tests;
