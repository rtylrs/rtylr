use std::sync::Arc;

use axum::extract::{Path, RawQuery, Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{
    contract_body, first_query_value, json_response, parse_query_i32, parse_query_i64,
    validation_error_response,
};
use voxie_contracts::contracts::common::pagination::v1::types::PaginationResponse;
use voxie_contracts::contracts::hub::developer::v1::types as developer;

use crate::developer::domain::{
    ApiKeyRecord, DeveloperError, WebhookDeliveryRecord, WebhookRecord,
};
use crate::developer::service::{resolve_delivery_pagination, DeveloperService};
use crate::util::{error, fmt_ts_opt, fmt_ts_zero, parse_path_i64, permission_denied};

pub fn router(service: Arc<DeveloperService>) -> Router {
    Router::new()
        .route(
            "/hub/developer/v1/api-keys",
            get(list_api_keys).post(create_api_key),
        )
        .route("/hub/developer/v1/api-keys/revoke", post(revoke_api_key))
        .route(
            "/hub/developer/v1/webhooks",
            get(list_webhooks).post(create_webhook),
        )
        .route(
            "/hub/developer/v1/webhooks/deliveries",
            get(list_webhook_deliveries),
        )
        .route(
            "/hub/developer/v1/webhooks/{id}",
            axum::routing::put(update_webhook).delete(delete_webhook),
        )
        .route(
            "/hub/developer/v1/webhooks/{id}/rotate-secret",
            post(rotate_webhook_secret),
        )
        .with_state(service)
}

fn has_developer_permission(user: Option<&AuthUser>) -> bool {
    user.is_some_and(|user| {
        user.has_dashboard_permission("hub:api_keys:manage") || user.is_business_admin()
    })
}

async fn resolve_business(service: &DeveloperService, user: &AuthUser) -> Result<i64, Response> {
    service
        .tenant
        .resolve_business_id(user.business_id, user.user_id)
        .await
        .map_err(|_| permission_denied())
}

fn api_key_payload(key: ApiKeyRecord) -> developer::ApiKey {
    developer::ApiKey {
        id: key.id,
        name: key.name,
        key_prefix: key.key_prefix,
        scopes: key.scopes,
        created_at: fmt_ts_zero(key.created_at),
        last_used_at: fmt_ts_opt(key.last_used_at),
        expires_at: fmt_ts_opt(key.expires_at),
        is_active: key.is_active,
    }
}

fn webhook_payload(webhook: WebhookRecord) -> developer::Webhook {
    developer::Webhook {
        id: webhook.id,
        url: webhook.url,
        events: webhook.events,
        is_active: webhook.is_active,
        created_at: fmt_ts_zero(webhook.created_at),
        last_triggered_at: fmt_ts_opt(webhook.last_triggered_at),
    }
}

fn delivery_payload(delivery: WebhookDeliveryRecord) -> developer::WebhookDelivery {
    developer::WebhookDelivery {
        id: delivery.id,
        webhook_id: delivery.webhook_id,
        event_id: delivery.event_id,
        event_type: delivery.event_type,
        status: delivery.status,
        attempts: delivery.attempts,
        max_attempts: delivery.max_attempts,
        response_status: delivery.response_status,
        last_error: delivery.last_error,
        next_attempt_at: fmt_ts_opt(delivery.next_attempt_at),
        delivered_at: fmt_ts_opt(delivery.delivered_at),
        created_at: fmt_ts_zero(delivery.created_at),
    }
}

fn webhook_error(error_value: DeveloperError, fallback: &str) -> Response {
    match error_value {
        DeveloperError::InvalidWebhook(detail) => error(StatusCode::BAD_REQUEST, &detail),
        DeveloperError::WebhookNotFound => error(StatusCode::NOT_FOUND, "Webhook not found"),
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, fallback),
    }
}

async fn list_api_keys(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let keys = match service.list_api_keys(business_id).await {
        Ok(keys) => keys,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list API keys"),
    };
    json_response(
        StatusCode::OK,
        &developer::ListApiKeysResponse {
            keys: keys.into_iter().map(api_key_payload).collect(),
        },
    )
}

async fn create_api_key(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: developer::CreateApiKeyRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.name.is_empty() {
        violations.push("name is required".to_string());
    }
    if req.scopes.is_empty() {
        violations.push("scopes must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let name = req.name.trim();
    if name.is_empty() {
        return error(StatusCode::BAD_REQUEST, "Name is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .create_api_key(user.user_id, business_id, name, &req.scopes)
        .await
    {
        Ok((id, key)) => json_response(
            StatusCode::OK,
            &developer::CreateApiKeyResponse {
                id,
                key,
                message: "API key created".into(),
            },
        ),
        Err(DeveloperError::InvalidApiKey(detail)) => error(StatusCode::BAD_REQUEST, &detail),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create API key",
        ),
    }
}

async fn revoke_api_key(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: developer::RevokeApiKeyRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    if req.id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Key id is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.revoke_api_key(business_id, req.id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &developer::RevokeApiKeyResponse {
                message: "API key revoked".into(),
            },
        ),
        Err(DeveloperError::ApiKeyNotFound) => error(StatusCode::NOT_FOUND, "API key not found"),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to revoke API key",
        ),
    }
}

async fn list_webhooks(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
) -> Response {
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let webhooks = match service.list_webhooks(business_id).await {
        Ok(webhooks) => webhooks,
        Err(_) => return error(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list webhooks"),
    };
    json_response(
        StatusCode::OK,
        &developer::ListWebhooksResponse {
            webhooks: webhooks.into_iter().map(webhook_payload).collect(),
        },
    )
}

async fn create_webhook(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    request: Request,
) -> Response {
    let req: developer::CreateWebhookRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut violations = Vec::new();
    if req.url.is_empty() {
        violations.push("url is required".to_string());
    }
    if req.events.is_empty() {
        violations.push("events must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    if req.url.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "URL is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .create_webhook(user.user_id, business_id, &req.url, &req.events)
        .await
    {
        Ok((id, secret)) => json_response(
            StatusCode::OK,
            &developer::CreateWebhookResponse {
                id,
                message: "Webhook created".into(),
                secret,
            },
        ),
        Err(DeveloperError::InvalidWebhook(detail)) => error(StatusCode::BAD_REQUEST, &detail),
        Err(_) => error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create webhook",
        ),
    }
}

async fn update_webhook(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: developer::UpdateWebhookRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    let mut violations = Vec::new();
    if req.id <= 0 {
        violations.push("id must be greater than 0".to_string());
    }
    if req.url.is_empty() {
        violations.push("url is required".to_string());
    }
    if req.events.is_empty() {
        violations.push("events must have at least 1 items".to_string());
    }
    if !violations.is_empty() {
        return validation_error_response(violations);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    if req.id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Webhook id is required");
    }
    if req.url.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "URL is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service
        .update_webhook(business_id, req.id, &req.url, &req.events, req.is_active)
        .await
    {
        Ok(webhook) => json_response(
            StatusCode::OK,
            &developer::UpdateWebhookResponse {
                webhook: Some(Box::new(webhook_payload(webhook))),
            },
        ),
        Err(error_value) => webhook_error(error_value, "Failed to update webhook"),
    }
}

async fn delete_webhook(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
) -> Response {
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    if id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    if id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Webhook id is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.delete_webhook(business_id, id).await {
        Ok(()) => json_response(
            StatusCode::OK,
            &developer::DeleteWebhookResponse {
                message: "Webhook deleted".into(),
            },
        ),
        Err(error_value) => webhook_error(error_value, "Failed to delete webhook"),
    }
}

async fn rotate_webhook_secret(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    Path(raw_id): Path<String>,
    request: Request,
) -> Response {
    let mut req: developer::RotateWebhookSecretRequest = match contract_body(request).await {
        Ok(value) => value,
        Err(response) => return response,
    };
    let id = match parse_path_i64(&raw_id, "id") {
        Ok(id) => id,
        Err(response) => return response,
    };
    req.id = id;
    if req.id <= 0 {
        return validation_error_response(vec!["id must be greater than 0".into()]);
    }
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    if req.id <= 0 {
        return error(StatusCode::BAD_REQUEST, "Webhook id is required");
    }
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.rotate_webhook_secret(business_id, req.id).await {
        Ok(secret) => json_response(
            StatusCode::OK,
            &developer::RotateWebhookSecretResponse { secret },
        ),
        Err(error_value) => webhook_error(error_value, "Failed to rotate webhook secret"),
    }
}

async fn list_webhook_deliveries(
    State(service): State<Arc<DeveloperService>>,
    auth_user: Option<Extension<AuthUser>>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let webhook_id = match parse_query_i64(raw_query.as_deref(), "webhook_id") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let status = first_query_value(raw_query.as_deref(), "status").unwrap_or_default();
    let page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let limit = match parse_query_i32(raw_query.as_deref(), "limit") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let user = auth_user.as_ref().map(|Extension(user)| user);
    if !has_developer_permission(user) {
        return permission_denied();
    }
    let user = user.expect("checked");
    let business_id = match resolve_business(&service, user).await {
        Ok(id) => id,
        Err(response) => return response,
    };
    let (resolved_page, resolved_limit, offset) = resolve_delivery_pagination(page, limit);
    let (deliveries, total) = match service
        .list_deliveries(
            business_id,
            webhook_id,
            &status,
            i64::from(resolved_limit),
            offset,
        )
        .await
    {
        Ok(result) => result,
        Err(_) => {
            return error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to list webhook deliveries",
            )
        }
    };
    let payloads: Vec<developer::WebhookDelivery> =
        deliveries.into_iter().map(delivery_payload).collect();
    let returned = payloads.len();
    let limit_i64 = i64::from(resolved_limit);
    let total_pages = if resolved_limit > 0 {
        ((total + limit_i64 - 1) / limit_i64) as i32
    } else {
        0
    };
    let has_next = i64::from(resolved_page - 1) * limit_i64 + (returned as i64) < total;
    json_response(
        StatusCode::OK,
        &developer::ListWebhookDeliveriesResponse {
            deliveries: payloads,
            pagination: Some(Box::new(PaginationResponse {
                page: resolved_page,
                limit: resolved_limit,
                total: total as i32,
                total_pages,
                has_next,
                has_prev: resolved_page > 1,
            })),
        },
    )
}
