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
            "/hub/notification/v1/preferences",
            axum::routing::get(settings::read).put(settings::save),
        )
        .route(
            "/hub/notification/v1/preferences/workspace",
            put(settings::workspace),
        )
        .route(
            "/hub/notification/v1/preferences/reset",
            post(settings::reset),
        )
        .route(
            "/hub/notification/v1/notifications",
            axum::routing::get(list),
        )
        .route(
            "/hub/notification/v1/levels",
            axum::routing::get(levels).put(set_level),
        )
        .route("/hub/notification/v1/mutes", axum::routing::get(mutes))
        .route("/hub/notification/v1/mutes/remove", post(unmute))
        .route("/hub/notification/v1/notifications/{id}/mute", post(mute))
        .route(
            "/hub/notification/v1/keywords",
            axum::routing::get(keywords).put(set_keywords),
        )
        .route(
            "/hub/notification/v1/important-people",
            axum::routing::get(people).put(set_people),
        )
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
use crate::application::PreferenceError;
async fn list(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Response, Response> {
    use onion_platform::http::{first_query_value, parse_query_i32};
    let raw = raw.as_deref();
    let boolean = |key: &str| match first_query_value(raw, key).as_deref() {
        None | Some("false") => Ok(false),
        Some("true") => Ok(true),
        _ => Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("invalid query parameter {key}: must be true or false"),
        )),
    };
    let limit = parse_query_i32(raw, "limit")?;
    let filter = crate::domain::Filter {
        limit: if limit <= 0 { 100 } else { limit.min(100) },
        app: first_query_value(raw, "app").unwrap_or_default(),
        kind: first_query_value(raw, "kind").unwrap_or_default(),
        unread: boolean("unread")?,
        done: boolean("done")?,
        needs_you: boolean("needs_you")?,
    };
    let r = caller(&s, &u).await?;
    if !filter.valid() {
        return Err(onekit_error_response(
            StatusCode::BAD_REQUEST,
            "Unknown filter",
        ));
    }
    let cursor =
        onion_platform::cursor::decode(&first_query_value(raw, "cursor").unwrap_or_default())
            .map_err(|e| onekit_error_response(StatusCode::BAD_REQUEST, e))?;
    let page = s.store.list(r, filter, cursor).await.map_err(|error| {
        eprintln!(
            "notifications: list failed for business {} and user {}: {error}",
            r.business, r.user
        );
        preference_error(PreferenceError::Storage, "list notifications")
    })?;
    Ok(json_response(StatusCode::OK, &page))
}
async fn levels(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let levels = s
        .store
        .levels(caller(&s, &u).await?)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "load notification levels"))?;
    Ok(json_response(
        StatusCode::OK,
        &ListNotificationLevelsResponse { levels },
    ))
}
async fn set_level(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: SetNotificationLevelRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("app", &body.app);
    checks.required("scope_type", &body.scope_type);
    checks.required("level", &body.level);
    checks.finish()?;
    let level = NotificationLevel {
        app: body.app,
        scope_type: body.scope_type,
        scope_id: body.scope_id,
        level: body.level,
    };
    s.set_level(caller(&s, &u).await?, &level)
        .await
        .map_err(|e| preference_error(e, "save the notification level"))?;
    Ok(json_response(
        StatusCode::OK,
        &SetNotificationLevelResponse {
            level: Some(Box::new(level)),
        },
    ))
}
async fn mutes(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let response = s
        .store
        .mutes(caller(&s, &u).await?)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "load muted notifications"))?;
    Ok(json_response(StatusCode::OK, &response))
}
async fn mute(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    Path(raw): Path<String>,
) -> Result<Response, Response> {
    let notification = id(&raw)?;
    if !s
        .store
        .mute(caller(&s, &u).await?, notification)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "mute notifications"))?
    {
        return Err(onekit_error_response(
            StatusCode::NOT_FOUND,
            "Notification not found",
        ));
    }
    Ok(json_response(
        StatusCode::OK,
        &MuteNotificationResponse {
            message: "Muted".into(),
        },
    ))
}
async fn unmute(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    req: Request,
) -> Result<Response, Response> {
    let body: RemoveMuteRequest = contract_body(req).await?;
    let mut checks = ContractChecks::default();
    checks.required("app", &body.app);
    checks.required("subject_type", &body.subject_type);
    checks.required_positive("subject_id", Some(body.subject_id));
    checks.finish()?;
    s.store
        .unmute(caller(&s, &u).await?, body)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "unmute notifications"))?;
    Ok(json_response(
        StatusCode::OK,
        &RemoveMuteResponse {
            message: "Unmuted".into(),
        },
    ))
}
use onion_platform::http::ContractChecks;
pub(super) fn preference_error(e: PreferenceError, action: &str) -> Response {
    match e {
        PreferenceError::Invalid(reason) => onekit_error_response(
            StatusCode::BAD_REQUEST,
            &format!("notifications: invalid preference: {reason}"),
        ),
        PreferenceError::Storage => onekit_error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to {action}"),
        ),
    }
}
async fn keywords(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    let r = caller(&s, &u).await?;
    let keywords = s
        .keywords(r, None)
        .await
        .map_err(|e| preference_error(e, "load keywords"))?;
    Ok(json_response(
        StatusCode::OK,
        &NotificationKeywordsResponse { keywords },
    ))
}
async fn set_keywords(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let body: SetNotificationKeywordsRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.max_items("keywords", body.keywords.len(), 40);
    checks.finish()?;
    let r = caller(&s, &u).await?;
    let keywords = s
        .keywords(r, Some(body.keywords))
        .await
        .map_err(|e| preference_error(e, "save keywords"))?;
    Ok(json_response(
        StatusCode::OK,
        &NotificationKeywordsResponse { keywords },
    ))
}
async fn people(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
) -> Result<Response, Response> {
    important(&s, &u, None).await
}
async fn set_people(
    State(s): State<Inbox>,
    Extension(u): Extension<AuthUser>,
    request: Request,
) -> Result<Response, Response> {
    let body: SetImportantPeopleRequest = contract_body(request).await?;
    let mut checks = ContractChecks::default();
    checks.max_items("user_ids", body.user_ids.len(), 40);
    checks.finish()?;
    important(&s, &u, Some(body.user_ids)).await
}
async fn important(
    s: &Inbox,
    u: &AuthUser,
    replace: Option<Vec<i64>>,
) -> Result<Response, Response> {
    let r = caller(s, u).await?;
    let action = if replace.is_some() {
        "save important people"
    } else {
        "load important people"
    };
    let user_ids = s
        .people(r, replace)
        .await
        .map_err(|e| preference_error(e, action))?;
    let people = s
        .choices(r)
        .await
        .map_err(|_| preference_error(PreferenceError::Storage, "load people"))?
        .into_iter()
        .map(|(user_id, name)| ImportantPerson { user_id, name })
        .collect();
    Ok(json_response(
        StatusCode::OK,
        &ImportantPeopleResponse { user_ids, people },
    ))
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
mod settings;
