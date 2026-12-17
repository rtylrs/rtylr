use std::sync::Arc;

use axum::extract::{RawQuery, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use onion_platform::auth::AuthUser;
use onion_platform::http::{json_response, onekit_error_response, parse_query_i32};
use voxie_contracts::contracts::support::inbox::v1::types::{
    GetUnreadCountRequest, GetUnreadCountResponse, InboxItem, ListInboxRequest, ListInboxResponse,
};

use crate::application::SupportInboxService;

pub fn router(service: Arc<SupportInboxService>) -> Router {
    Router::new()
        .route("/support/inbox/v1/inbox", get(list_inbox))
        .route(
            "/support/inbox/v1/inbox/unread-count",
            get(get_unread_count),
        )
        .with_state(service)
}

fn format_time(value: Option<chrono::NaiveDateTime>) -> String {
    value
        .map(|time| time.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

async fn list_inbox(
    State(service): State<Arc<SupportInboxService>>,
    Extension(auth_user): Extension<AuthUser>,
    RawQuery(raw_query): RawQuery,
) -> Response {
    let mut page = match parse_query_i32(raw_query.as_deref(), "page") {
        Ok(value) => value,
        Err(response) => return response,
    };
    let mut page_size = match parse_query_i32(raw_query.as_deref(), "page_size") {
        Ok(value) => value,
        Err(response) => return response,
    };
    if page < 1 {
        page = 1;
    }
    if page_size < 1 {
        page_size = 20;
    }
    let _ = ListInboxRequest::default();
    let (items, total) = match service.list(auth_user.business_id, page, page_size).await {
        Ok(result) => result,
        Err(_) => {
            return onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Failed to list inbox")
        }
    };
    json_response(
        StatusCode::OK,
        &ListInboxResponse {
            inbox: items
                .into_iter()
                .map(|item| InboxItem {
                    ticket_id: item.ticket_id,
                    customer_name: item.customer_name,
                    customer_email: item.customer_email,
                    subject: item.subject,
                    status: item.status,
                    priority: item.priority,
                    channel: item.channel,
                    last_message: item.last_message,
                    last_message_at: format_time(item.last_message_at),
                    message_count: item.message_count,
                })
                .collect(),
            total: total as i32,
            page,
            page_size,
        },
    )
}

async fn get_unread_count(
    State(service): State<Arc<SupportInboxService>>,
    Extension(auth_user): Extension<AuthUser>,
) -> Response {
    let _ = GetUnreadCountRequest::default();
    let count = match service.unread_count(auth_user.business_id).await {
        Ok(count) => count,
        Err(_) => {
            return onekit_error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to get unread count",
            )
        }
    };
    json_response(
        StatusCode::OK,
        &GetUnreadCountResponse {
            count: count as i32,
        },
    )
}
