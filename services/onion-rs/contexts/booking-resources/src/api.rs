use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::booking::resource::v1::types::{
    CreateResourceRequest, CreateResourceResponse, DeleteResourceResponse, ListResourcesRequest,
    ListResourcesResponse, Resource, UpdateResourceRequest, UpdateResourceResponse,
};

use crate::application::BookingResourcesService;
use crate::domain::ResourceInput;

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<BookingResourcesService>) -> Router {
    Router::new()
        .route(
            "/booking/resource/v1/resources",
            get(list_resources).post(create_resource),
        )
        .route(
            "/booking/resource/v1/resources/{id}",
            axum::routing::put(update_resource).delete(delete_resource),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn resource_payload(resource: crate::domain::Resource) -> Resource {
    Resource {
        id: resource.id,
        owner_id: resource.owner_id,
        business_id: resource.business_id,
        name: resource.name,
        r#type: resource.resource_type,
        capacity: resource.capacity,
        is_active: resource.is_active,
        created_at: format_time(resource.created_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => Ok(T::default()),
        Some(start) if &bytes[start..] == b"null" => Ok(T::default()),
        Some(_) => serde_json::from_slice::<T>(bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")),
    }
}

async fn resolve_business(
    service: &BookingResourcesService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    if auth_user.user_id == 0 {
        return Err(onekit_error_response(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
        ));
    }
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

async fn list_resources(
    State(service): State<Arc<BookingResourcesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListResourcesRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let resources = match service.list(business_id).await {
        Ok(resources) => resources,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list resources",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListResourcesResponse {
            resources: resources.into_iter().map(resource_payload).collect(),
        },
    )
}

async fn create_resource(
    State(service): State<Arc<BookingResourcesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateResourceRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.name.is_empty() {
        return validation_error_response(vec!["name is required".to_string()]);
    }
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Name is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(
            business_id,
            &ResourceInput {
                name,
                resource_type: req.r#type,
                capacity: req.capacity,
                is_active: req.is_active,
            },
        )
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create resource",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateResourceResponse {
            id,
            message: "Resource created".to_string(),
        },
    )
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn update_resource(
    State(service): State<Arc<BookingResourcesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let mut req: UpdateResourceRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let input = ResourceInput {
        name: req.name.trim().to_string(),
        resource_type: req.r#type,
        capacity: req.capacity,
        is_active: req.is_active,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.update(business_id, req.id, &input).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update resource",
        );
    }
    json_response(
        StatusCode::OK,
        &UpdateResourceResponse {
            message: "Resource updated".to_string(),
        },
    )
}

async fn delete_resource(
    State(service): State<Arc<BookingResourcesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".to_string()]);
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    if service.delete(business_id, id).await.is_err() {
        return onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete resource",
        );
    }
    json_response(
        StatusCode::OK,
        &DeleteResourceResponse {
            message: "Resource deleted".to_string(),
        },
    )
}
