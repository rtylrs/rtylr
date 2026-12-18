use crate::{
    application::Inbox,
    domain::{Change, InboxError, Recipient},
};
use axum::{
    extract::{Path, Request, State},
    http::StatusCode,
    response::Response,
    routing::{patch, post, put},
    Extension, Router,
};
use chrono::{DateTime, SecondsFormat, Utc};
use onion_platform::{
    auth::AuthUser,
    http::{contract_body, json_response, onekit_error_response, validation_error_response},
};
use voxie_contracts::contracts::hub::notification::v1::types::*;

pub fn inbox_router(inbox: Inbox) -> Router {
    Router::new()
        .route(
            "/hub/notification/v1/notifications/read-all",
            patch(read_all),
        )
        .route("/hub/notification/v1/notifications/{id}/read", patch(read))
        .route("/hub/notification/v1/notifications/{id}/done", patch(done))
        .route(
            "/hub/notification/v1/notifications/{id}/snooze",
            patch(snooze),
        )
        .route("/hub/notification/v1/notifications/bulk", post(bulk))
        .route("/hub/notification/v1/pause", put(pause))
        .with_state(inbox)
}

fn id(raw: &str) -> Result<i64, Response> {
    let value = raw.parse::<i64>().map_err(|_| {
        onekit_error_response(
            StatusCode::BAD_REQUEST,
            "invalid path parameter id: must be an integer",
        )
    })?;
    if value <= 0 {
        return Err(validation_error_response(vec![
            "id must be greater than 0".into()
        ]));
    }
    Ok(value)
}

fn until(raw: &str) -> Result<Option<DateTime<Utc>>, Response> {
    if raw.is_empty() {
        return Ok(None);
    }
    DateTime::parse_from_rfc3339(raw)
        .map(|date| Some(date.with_timezone(&Utc)))
        .map_err(|_| {
            onekit_error_response(StatusCode::BAD_REQUEST, "until must be an RFC 3339 time")
        })
}

async fn caller(inbox: &Inbox, user: &AuthUser) -> Result<Recipient, Response> {
    inbox.recipient(user).await.map_err(|_| {
        onekit_error_response(
            StatusCode::FORBIDDEN,
            "You don't have permission to access this resource",
        )
    })
}

async fn apply(
    inbox: &Inbox,
    recipient: Recipient,
    change: Result<Change, InboxError>,
    failure: &str,
) -> Result<u64, Response> {
    let result = match change {
        Ok(change) => inbox.apply(recipient, change).await,
        Err(error) => Err(error),
    };
    result.map_err(|err| match err {
        InboxError::Invalid(message) => onekit_error_response(StatusCode::BAD_REQUEST, message),
        InboxError::NotFound => {
            onekit_error_response(StatusCode::NOT_FOUND, "Notification not found")
        }
        InboxError::Storage => onekit_error_response(StatusCode::INTERNAL_SERVER_ERROR, failure),
    })
}

async fn read_all(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    contract_body::<MarkAllReadRequest>(request).await?;
    let recipient = caller(&inbox, &user).await?;
    apply(
        &inbox,
        recipient,
        Ok(Change::ReadAll),
        "Failed to mark all notifications as read",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &MarkAllReadResponse {
            message: "All notifications marked as read".into(),
        },
    ))
}

async fn read(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    contract_body::<MarkNotificationReadRequest>(request).await?;
    let change = Change::Read(id(&raw)?);
    let recipient = caller(&inbox, &user).await?;
    apply(
        &inbox,
        recipient,
        Ok(change),
        "Failed to mark notification as read",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &MarkNotificationReadResponse {
            message: "Notification marked as read".into(),
        },
    ))
}

async fn done(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    contract_body::<MarkNotificationDoneRequest>(request).await?;
    let change = Change::Done(id(&raw)?);
    let recipient = caller(&inbox, &user).await?;
    apply(
        &inbox,
        recipient,
        Ok(change),
        "Failed to mark notification as done",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &MarkNotificationDoneResponse {
            message: "Notification marked as done".into(),
        },
    ))
}

async fn snooze(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, Response> {
    let req = contract_body::<SnoozeNotificationRequest>(request).await?;
    let notification = id(&raw)?;
    let recipient = caller(&inbox, &user).await?;
    let change = Change::snooze(notification, until(&req.until)?, Utc::now());
    apply(
        &inbox,
        recipient,
        change,
        "Failed to snooze the notification",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &SnoozeNotificationResponse {
            message: "Snoozed".into(),
        },
    ))
}

async fn bulk(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req = contract_body::<BulkNotificationsRequest>(request).await?;
    let mut violations = Vec::new();
    if req.action.is_empty() {
        violations.push("action is required".into());
    }
    if req.ids.is_empty() {
        violations.push("ids must have at least 1 items".into());
    }
    if req.ids.len() > 200 {
        violations.push("ids must have at most 200 items".into());
    }
    if !violations.is_empty() {
        return Err(validation_error_response(violations));
    }
    let recipient = caller(&inbox, &user).await?;
    let change = Change::bulk(
        &req.action,
        req.ids,
        until(req.until.as_deref().unwrap_or_default())?,
        Utc::now(),
    );
    let changed = apply(
        &inbox,
        recipient,
        change,
        "Failed to update the notifications",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &BulkNotificationsResponse {
            changed: changed.min(200) as i32,
        },
    ))
}

async fn pause(
    State(inbox): State<Inbox>,
    Extension(user): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let req = contract_body::<PauseNotificationsRequest>(request).await?;
    let recipient = caller(&inbox, &user).await?;
    let end = until(&req.until)?;
    apply(
        &inbox,
        recipient,
        Change::pause(end, Utc::now()),
        "Failed to pause notifications",
    )
    .await?;
    Ok(json_response(
        StatusCode::OK,
        &PauseNotificationsResponse {
            paused_until: end
                .map(|time| time.to_rfc3339_opts(SecondsFormat::Secs, true))
                .unwrap_or_default(),
        },
    ))
}
