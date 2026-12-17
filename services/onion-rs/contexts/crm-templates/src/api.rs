use std::sync::Arc;

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::authorization::APP_CRM;
use onion_platform::http::{json_response, onekit_error_response, validation_error_response};
use voxie_contracts::contracts::crm::template::v1::types::{
    CreateTemplateRequest, CreateTemplateResponse, DeleteTemplateResponse, ListTemplatesRequest,
    ListTemplatesResponse, Template, UpdateTemplateBody, UpdateTemplateRequest,
    UpdateTemplateResponse,
};

use crate::application::TemplatesService;
use crate::domain::{TemplateError, TemplateInput, TemplateUpdateInput};

const MAX_REQUEST_BODY_BYTES: usize = 4 << 20;
const PERMISSION_DENIED: &str = "You don't have permission to access this resource";

pub fn router(service: Arc<TemplatesService>) -> Router {
    Router::new()
        .route(
            "/crm/template/v1/templates",
            get(list_templates).post(create_template),
        )
        .route(
            "/crm/template/v1/templates/{id}",
            axum::routing::put(update_template).delete(delete_template),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    match value {
        Some(time) => time.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        None => "0001-01-01T00:00:00Z".to_string(),
    }
}

fn template_payload(template: crate::domain::Template) -> Template {
    Template {
        id: template.id,
        owner_id: template.owner_id,
        name: template.name,
        r#type: template.template_type,
        subject: template.subject,
        body: template.body,
        variables: if template.variables.is_empty() {
            "[]".to_string()
        } else {
            String::from_utf8_lossy(&template.variables).into_owned()
        },
        is_active: template.is_active,
        created_at: format_time(template.created_at),
        updated_at: format_time(template.updated_at),
    }
}

async fn read_body_bytes(request: Request) -> Result<Vec<u8>, Response> {
    let (_parts, body) = request.into_parts();
    axum::body::to_bytes(body, MAX_REQUEST_BODY_BYTES)
        .await
        .map(|bytes| bytes.to_vec())
        .map_err(|_| onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"))
}

fn is_empty_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    match trimmed {
        None => true,
        Some(start) => &bytes[start..] == b"null",
    }
}

fn decode_json<T: serde::de::DeserializeOwned + Default>(bytes: &[u8]) -> Result<T, Response> {
    if is_empty_json(bytes) {
        return Ok(T::default());
    }
    serde_json::from_slice::<T>(bytes)
        .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))
}

async fn resolve_business(
    service: &TemplatesService,
    auth_user: &AuthUser,
) -> Result<i64, Response> {
    service
        .resolve_business_id(auth_user.business_id, auth_user.user_id)
        .await
        .map_err(|_| onekit_error_response(StatusCode::FORBIDDEN, PERMISSION_DENIED))
}

fn require_template_manager(auth_user: &AuthUser) -> Result<(), Response> {
    if auth_user.is_business_admin()
        || auth_user.has_app_permission(APP_CRM, "crm:templates:manage")
    {
        Ok(())
    } else {
        Err(onekit_error_response(
            StatusCode::FORBIDDEN,
            PERMISSION_DENIED,
        ))
    }
}

fn validate_template_fields(name: &str, template_type: &str, body: &str) -> Result<(), Response> {
    if name.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Template name is required",
        ));
    }
    if template_type.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Template type is required",
        ));
    }
    if body.trim().is_empty() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Template body is required",
        ));
    }
    Ok(())
}

fn variables_to_bytes(value: String) -> Result<Vec<u8>, Response> {
    if value.is_empty() {
        return Ok(b"[]".to_vec());
    }
    if serde_json::from_str::<serde_json::Value>(&value).is_err() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Template variables must be valid JSON",
        ));
    }
    Ok(value.into_bytes())
}

fn parse_path_id(raw: &str) -> Result<i64, Response> {
    raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })
}

async fn list_templates(
    State(service): State<Arc<TemplatesService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = ListTemplatesRequest::default();
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let items = match service.list(business_id).await {
        Ok(items) => items,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list templates",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &ListTemplatesResponse {
            templates: items.into_iter().map(template_payload).collect(),
        },
    )
}

async fn create_template(
    State(service): State<Arc<TemplatesService>>,
    Extension(auth_user): Extension<AuthUser>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let req: CreateTemplateRequest = match decode_json(&bytes) {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.r#type.is_empty() {
        violations.push("type is required".to_string());
    }
    if req.body.is_empty() {
        violations.push("body is required".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    if let Err(response) = require_template_manager(&auth_user) {
        return response;
    }
    if let Err(response) = validate_template_fields(&req.name, &req.r#type, &req.body) {
        return response;
    }
    let variables = match variables_to_bytes(req.variables) {
        Ok(variables) => variables,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let id = match service
        .create(&TemplateInput {
            owner_id: auth_user.user_id,
            business_id,
            name: req.name,
            template_type: req.r#type,
            subject: req.subject,
            body: req.body,
            variables,
            is_active: req.is_active,
        })
        .await
    {
        Ok(id) => id,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to create template",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &CreateTemplateResponse {
            template_id: id,
            message: "Template created successfully".to_string(),
        },
    )
}

async fn update_template(
    State(service): State<Arc<TemplatesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let bytes = match read_body_bytes(request).await {
        Ok(bytes) => bytes,
        Err(response) => return response,
    };
    let body: Option<Box<UpdateTemplateBody>> = if is_empty_json(&bytes) {
        None
    } else {
        match serde_json::from_slice::<UpdateTemplateBody>(&bytes) {
            Ok(value) => Some(Box::new(value)),
            Err(_) => {
                return onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body")
            }
        }
    };
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let req = UpdateTemplateRequest { id, body };
    if let Some(body) = &req.body {
        if body.name.is_empty() {
            return validation_error_response(vec!["body: name is required".to_string()]);
        }
    }
    if let Err(response) = require_template_manager(&auth_user) {
        return response;
    }
    if req.id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Template ID is required");
    }
    let Some(body) = req.body else {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Template name is required");
    };
    if let Err(response) = validate_template_fields(&body.name, &body.r#type, &body.body) {
        return response;
    }
    let variables = match variables_to_bytes(body.variables) {
        Ok(variables) => variables,
        Err(response) => return response,
    };
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .update(&TemplateUpdateInput {
            id: req.id,
            owner_id: auth_user.user_id,
            business_id,
            name: body.name,
            template_type: body.r#type,
            subject: body.subject,
            body: body.body,
            variables,
            is_active: body.is_active,
        })
        .await
    {
        Ok(()) => json_response(
            StatusCode::OK,
            &UpdateTemplateResponse {
                message: "Template updated successfully".to_string(),
            },
        ),
        Err(TemplateError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Template not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to update template",
        ),
    }
}

async fn delete_template(
    State(service): State<Arc<TemplatesService>>,
    Extension(auth_user): Extension<AuthUser>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_id(&raw_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    if let Err(response) = require_template_manager(&auth_user) {
        return response;
    }
    if id == 0 {
        return onekit_error_response(StatusCode::BAD_REQUEST, "Template ID is required");
    }
    let business_id = match resolve_business(&service, &auth_user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &DeleteTemplateResponse {
                message: "Template deleted successfully".to_string(),
            },
        ),
        Err(TemplateError::NotFound) => {
            onekit_error_response(StatusCode::NOT_FOUND, "Template not found")
        }
        Err(_) => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to delete template",
        ),
    }
}
