use crate::{application::Inbox, domain::Page};
use axum::{
    extract::{Path, RawQuery, Request, State},
    http::StatusCode,
    response::Response,
    routing::{get, put},
    Extension, Router,
};
use onion_platform::{
    auth::AuthUser,
    http::{json_response, onekit_error_response, parse_query_i32, read_limited_body},
};
use std::sync::Arc;
use voxie_contracts::contracts::{
    common::pagination::v1::types::PaginationResponse, flow::notification::v1::types::*,
};

pub fn router(inbox: Arc<Inbox>) -> Router {
    Router::new()
        .route("/flow/notification/v1/notifications", get(list))
        .route("/flow/notification/v1/notifications/{id}/read", put(mark))
        .route(
            "/flow/notification/v1/notifications/read-all",
            put(mark_all),
        )
        .with_state(inbox)
}

fn denied(_: String) -> Response {
    onekit_error_response(
        StatusCode::FORBIDDEN,
        "You don't have permission to access this resource",
    )
}
fn internal(_: String) -> Response {
    onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
}

async fn list(
    State(inbox): State<Arc<Inbox>>,
    Extension(auth): Extension<AuthUser>,
    RawQuery(query): RawQuery,
) -> Result<Response, Response> {
    let page = Page::new(
        parse_query_i32(query.as_deref(), "page")?,
        parse_query_i32(query.as_deref(), "limit")?,
    );
    let recipient = inbox.recipient(&auth).await.map_err(denied)?;
    let (rows, total) = inbox.store.list(recipient, &page).await.map_err(internal)?;
    let limit = i64::from(page.limit);
    let pagination = PaginationResponse {
        page: page.number,
        limit: page.limit,
        total: total as i32,
        total_pages: ((total + limit - 1) / limit) as i32,
        has_next: page.offset() + (rows.len() as i64) < total,
        has_prev: page.number > 1,
    };
    let notifications = rows
        .into_iter()
        .map(|n| Notification {
            actor_initials: n.initials(),
            id: n.id,
            r#type: n.kind,
            title: n.title,
            description: n.description,
            task_id: n.task_id.map(|id| id.to_string()).unwrap_or_default(),
            task_title: n.task_title,
            actor_id: n.actor_id,
            actor_name: n.actor_name,
            project: n.project,
            project_color: n.project_color,
            read: n.read,
            timestamp: n
                .created
                .map(|date| date.format("%Y-%m-%dT%H:%M:%SZ").to_string())
                .unwrap_or_else(|| "0001-01-01T00:00:00Z".into()),
        })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ListNotificationsResponse {
            notifications,
            pagination: Some(Box::new(pagination)),
        },
    ))
}

async fn validate_body<T: serde::de::DeserializeOwned>(request: Request) -> Result<(), Response> {
    let bytes = read_limited_body(request.into_body(), 4 << 20)
        .await
        .map_err(|_| {
            onekit_error_response(StatusCode::PAYLOAD_TOO_LARGE, "request body too large")
        })?;
    if !bytes.iter().all(u8::is_ascii_whitespace) {
        serde_json::from_slice::<Option<T>>(&bytes)
            .map_err(|_| onekit_error_response(StatusCode::BAD_REQUEST, "invalid request body"))?;
    }
    Ok(())
}

async fn mark(
    State(inbox): State<Arc<Inbox>>,
    Extension(auth): Extension<AuthUser>,
    Path(id): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    validate_body::<MarkNotificationReadRequest>(request).await?;
    let id = id.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })?;
    if id <= 0 {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Invalid notification id",
        ));
    }
    let recipient = inbox.recipient(&auth).await.map_err(denied)?;
    inbox
        .store
        .mark_read(recipient, Some(id))
        .await
        .map_err(internal)?;
    Ok(json_response(
        StatusCode::OK,
        &MarkNotificationReadResponse {},
    ))
}

async fn mark_all(
    State(inbox): State<Arc<Inbox>>,
    Extension(auth): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    validate_body::<MarkAllNotificationsReadRequest>(request).await?;
    let recipient = inbox.recipient(&auth).await.map_err(denied)?;
    inbox
        .store
        .mark_read(recipient, None)
        .await
        .map_err(internal)?;
    Ok(json_response(
        StatusCode::OK,
        &MarkAllNotificationsReadResponse {},
    ))
}
